// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright 2013 - UDS/CNRS
// The Aladin Lite program is distributed under the terms
// of the GNU Lesser General Public License version 3
// or (at your option) any later version.
//
// This file is part of Aladin Lite.
//
//    Aladin Lite is free software: you can redistribute it and/or modify
//    it under the terms of the GNU Lesser General Public License as published by
//    the Free Software Foundation, either version 3 of the License, or
//    (at your option) any later version.
//
//    Aladin Lite is distributed in the hope that it will be useful,
//    but WITHOUT ANY WARRANTY; without even the implied warranty of
//    MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
//    GNU Lesser General Public License for more details.
//
//    You should have received a copy of the GNU Lesser General Public License
//    along with Aladin Lite. If not, see <https://www.gnu.org/licenses/>.
//


/******************************************************************************
 * Aladin Lite project
 * 
 * File ImageSurvey
 * 
 * Authors: Thomas Boch & Matthieu Baumann [CDS]
 * 
 *****************************************************************************/
import { Utils } from "./Utils";
import { HiPSDefinition } from "./HiPSDefinition.js";
import { MocServer } from "./MocServer.js";
import { RegTAP } from "./vo/RegTAP.js";

export let HiPSProperties = {};

HiPSProperties.fetchFromID = async function(ID) {
    // Use the MOCServer to retrieve the properties
    let fetchPropertiesFromRegistry = async () => {
        // Get the HiPS List from the registry
        const HiPSList = await RegTAP.harvestHiPSLists();

        // Get the list of HiPSes from an ID
        let hipsesMatching = null;
        for (var key of Object.keys(HiPSList)) {
            let hipses = HiPSList[key];

            if (key.includes(ID)) {
                hipsesMatching = hipses;
                break;
            }
        }

        if (!hipsesMatching) {
            // No HiPSes have been found
            throw 'HiPS with ' + ID + ' has not been found through the registry';
        }

        let hipsPropertiesPromises = hipsesMatching.map((hips) => {
            return HiPSProperties.fetchFromUrl(hips.hips_service_url);
        });

        let properties = await Promise.any(hipsPropertiesPromises);

        properties["hips_service_url"] = hipsesMatching[0].hips_service_url;
        for (var i = 1; i < hipsesMatching.length; i++) {
            properties[`hips_service_url_${i}`] = hipsesMatching[i].hips_service_url;
        }

        return [properties];
    };

    let metadata = await MocServer.fetchPropertiesFromID(ID)
        .then(async (metadata) => {
            if (RegTAP.HiPSList && (!metadata || metadata.length == 0)) {
                metadata = await fetchPropertiesFromRegistry();
            }
            
            return metadata;
        })
        .catch(fetchPropertiesFromRegistry)

    // We get the property here
    // 1. Ensure there is exactly one survey matching
    if (!metadata || metadata.length == 0) {
        throw 'No surveys matching have been found for the id: ' + ID;
    } else {
        let result;

        if (metadata.length > 1) {
            let matching = metadata.find((m) => m.ID === ID);
            if (matching) {
                result = matching;
            } else {
                result = metadata[0];
                console.warn("Multiple surveys are matching, please choose one. The chosen one is: " + result.ID);
            }
        } else {
            // Exactly one matching
            result = metadata[0];
        }

        return result;
    }
}

HiPSProperties.fetchFromUrl = async function(urlOrId, requestMode, requestCredentials) {
    let url;

    try {
        urlOrId = new URL(urlOrId);
    } catch (e) {
        // Relative path test
        try {
            urlOrId = Utils.getAbsoluteURL(urlOrId)
            urlOrId = new URL(urlOrId);
        } catch(e) {
            throw e;
        }
    }

    // Fetch the properties of the survey
    const HiPSServiceUrl = urlOrId.toString();
    
    url = HiPSServiceUrl;
    // Use the url for retrieving the HiPS properties
    // remove final slash
    if (url.slice(-1) === '/') {
        url = url.substr(0, url.length - 1);
    }
    url = url + '/properties';

    // make URL absolute
    url = Utils.getAbsoluteURL(url);
    // fix for HTTPS support --> will work for all HiPS served by CDS
    url = Utils.fixURLForHTTPS(url)


    let init = {};

    if (requestMode) {
        init = { mode: requestMode };
    } else if (Utils.requestCORSIfNotSameOrigin(url)) {
        init = { mode: 'cors' };
    }

    if (requestCredentials) {
        init.credentials = requestCredentials
    }

    let result = fetch(url, init)
        .then((response) => {
            if (response.status == 404) {
                return Promise.reject("Url points to nothing: " + url)
            } else {
                return response.text();
            }
        })
        .then(
            (response) => new Promise((resolve, reject) => {
                // We get the property here
                let metadata = HiPSDefinition.parseHiPSProperties(response);
                // 1. Ensure there is exactly one survey matching
                if (metadata && Object.keys(metadata).length > 0) {
                    // Set the service url if not found
                    if (!metadata.hips_frame || !metadata.hips_order) {
                        reject('Bad properties: do not contain the mandatory frame or order info')
                    } else {
                        if (!("hips_service_url" in metadata)) {
                            metadata.hips_service_url = HiPSServiceUrl;
                        }
                        resolve(metadata);
                    }
                } else {
                    reject('No surveys matching at this url: ' + HiPSServiceUrl);
                }
            })
        )

    return result;
}

HiPSProperties.fetchFromFile = function(file) {
    let url = URL.createObjectURL(file);
    return fetch(url)
        .then((response) => response.text())
        .then(
            (response) => new Promise((resolve, reject) => {
                // We get the property here
                let metadata = HiPSDefinition.parseHiPSProperties(response);

                URL.revokeObjectURL(url)

                // 1. Ensure there is exactly one survey matching
                if (metadata && Object.keys(metadata).length > 0) {
                    resolve(metadata)
                } else {
                    reject('No surveys matching in this file: ' + file.name);
                }
            })
        );
}

HiPSProperties.getFasterMirrorUrl = function (metadata) {
    const pingHiPSServiceUrl = async (baseUrl) => {
        baseUrl = Utils.fixURLForHTTPS(baseUrl);

        const controller = new AbortController()

        const maxTime = 1000;
        // 5 second timeout:
        const timeoutId = setTimeout(() => controller.abort(), maxTime)

        let startRequestTime = performance.now();
        let options = {
            //headers: { 'Cache-Control': 'no-cache' }, // Disable caching
            method: 'GET',
            signal: controller.signal,
            mode: 'cors',
            cache: "no-cache",
        };

        if (baseUrl.slice(-1) === '/') {
            baseUrl = baseUrl.substr(0, baseUrl.length - 1);
        }

        let validRequest = await fetch(baseUrl + '/properties', options)
            .then((resp) => {
                // completed request before timeout fired
                clearTimeout(timeoutId)

                if (resp.ok) {
                    // Resolve with the time duration of the request
                    return Promise.resolve(true);
                } else {
                    return Promise.resolve(false);
                }
            }).catch((e) => {
                return Promise.resolve(false);
            });
        const duration = performance.now() - startRequestTime;//the time needed to do the request

        return {duration, validRequest, baseUrl};
    };

    // Get all the possible hips_service_url urls
    let promises = [];
    let urls = [metadata.hips_service_url];

    promises.push(pingHiPSServiceUrl(metadata.hips_service_url));

    let numHiPSServiceURL = 1;
    while (metadata.hasOwnProperty("hips_service_url_" + numHiPSServiceURL.toString())) {
        const key = "hips_service_url_" + numHiPSServiceURL.toString();

        let curUrl = metadata[key];
        promises.push(pingHiPSServiceUrl(curUrl))
        numHiPSServiceURL += 1;

        urls.push(curUrl)
    }

    if (numHiPSServiceURL === 1) {
        return Promise.resolve(urls[0]);
    }

    return Promise.all(promises)
        .then((responses) => {
            // filter the ones that failed to not choose them
            // it may be a cors issue at this point
            let validResponses = responses.filter((resp) => { return resp.validRequest === true; });

            const getRandomIntInclusive = function (min, max) {
                min = Math.ceil(min);
                max = Math.floor(max);
                return Math.floor(Math.random() * (max - min + 1)) + min;
            };

            validResponses.sort((r1, r2) => {
                return r1.duration - r2.duration;
            });

            let newUrlResp;

            if (validResponses.length >= 2) {
                const isSecondUrlOk = ((validResponses[1].duration - validResponses[0].duration) / validResponses[0].duration) < 0.10;

                if (isSecondUrlOk) {
                    newUrlResp = validResponses[getRandomIntInclusive(0, 1)];
                } else {
                    newUrlResp = validResponses[0];
                }
            } else if (validResponses.length === 1) {
                newUrlResp = validResponses[0];
            } else {
                // no valid response => we return an error
                return Promise.reject('All mirrors urls have been tested:' + urls)
            }
            /*
            // check if there is a big difference from the current one
            let currUrlResp = validResponses.find((r) => r.baseUrl === currUrl)

            // it may happen that the url requested by the user is too slow hence discarded
            // for these cases, we automatically switch to the new fastest url.
            let urlChosen;
            if (currUrlResp && Math.abs(currUrlResp.duration - newUrlResp.duration) / Math.min(currUrlResp.duration, newUrlResp.duration) < 0.10) {
                // there is not enough difference => do not switch
                urlChosen = currUrlResp.baseUrl;
            } else {
                // good difference we take the best
                urlChosen = newUrlResp.baseUrl;
            }


            urlChosen = Utils.fixURLForHTTPS(urlChosen)
            */
            let urlChosen = newUrlResp.baseUrl;
            return urlChosen;
        })
}

// The properties are fetched once for all the Aladin Lite instances of the page.
// The faster mirror is also chosen once so that all the instances query the same tile urls.
const promises = new Map();
const memoize = (key, f) => {
    if (!promises.has(key)) {
        const promise = f();
        promises.set(key, promise);
        // Do not keep a failure so that it can be retried
        promise.catch(() => promises.delete(key));
    }

    return promises.get(key);
};

const fetchFromID = HiPSProperties.fetchFromID;
HiPSProperties.fetchFromID = (ID) => memoize("id " + ID, () => fetchFromID(ID));

const fetchFromUrl = HiPSProperties.fetchFromUrl;
HiPSProperties.fetchFromUrl = (urlOrId, requestMode, requestCredentials) =>
    memoize("url " + urlOrId + " " + requestMode + " " + requestCredentials, () => fetchFromUrl(urlOrId, requestMode, requestCredentials));

const getFasterMirrorUrl = HiPSProperties.getFasterMirrorUrl;
HiPSProperties.getFasterMirrorUrl = (metadata) =>
    memoize("mirror " + metadata.hips_service_url, () => getFasterMirrorUrl(metadata));
