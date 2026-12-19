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
 * File URLBuilder
 * 
 * Author: Thomas Boch[CDS]
 * 
 *****************************************************************************/
import { Coo } from './libs/astro/coo.js';
import { Utils } from './Utils';

export let URLBuilder = (function() {    

    let URLBuilder = {
        // VizieR main server followed by its mirrors (https://cds.unistra.fr/#vizier)
        VIZIER_MIRRORS: ['https://vizier.unistra.fr', 'https://vizier.cfa.harvard.edu', 'https://vizier.idia.ac.za'],

        buildSimbadCSURL: function(ra, dec, radiusDegrees, options) {
            let url = 'https://simbad.cds.unistra.fr/cone?RA=' + ra + '&DEC=' + dec + '&SR=' + radiusDegrees + '&RESPONSEFORMAT=votable';

            if (options && options.limit) {
                url += '&MAXREC=' + options.limit;
            }

            if (options && options.verbosity) {
                url += '&VERB=' + options.verbosity;
            }

            const orderBy = options && options.orderBy || 'nb_ref';
            url += '&ORDER_BY=' + orderBy;

            const orderDir = options && options.orderDir || 'DESC';
            url += '&ORDER_DIR=' + orderDir;

            return url;
        },

        buildNEDPositionCSURL: function(ra, dec, radiusDegrees) {
            //OLD return 'https://ned.ipac.caltech.edu/cgi-bin/nph-objsearch?search_type=Near+Position+Search&of=xml_main&RA=' + ra + '&DEC=' + dec + '&SR=' + radiusDegrees;
            return 'https://ned.ipac.caltech.edu/tap/sync?query=SELECT+*+FROM+objdir+WHERE+CONTAINS(POINT(\'J2000\',ra,dec),CIRCLE(\'J2000\',' + ra + ',' + dec + ',' + radiusDegrees + '))=1&LANG=ADQL&REQUEST=doQuery&FORMAT=votable'
        },

        buildNEDObjectCSURL: function(object, radiusDegrees) {
            return 'https://ned.ipac.caltech.edu/cgi-bin/nph-objsearch?search_type=Near+Name+Search&radius=' + (60 * radiusDegrees) + '&of=xml_main&objname=' + object;
        },

        buildSKAORucioCSURL: function(target, radiusDegrees) {
            let posParam;
            if (target && (typeof target === "object")) {
                if ('ra' in target && 'dec' in target) {
                    posParam = encodeURIComponent(target.ra) + '%20' + encodeURIComponent(target.dec);
                }
            }
            else {
                var isObjectName = /[a-zA-Z]/.test(target);
                if (isObjectName) {
                    posParam = encodeURIComponent(target);
                }
                else {
                    var coo = new Coo();
                    coo.parse(target);
                    posParam = encodeURIComponent(coo.lon) + '%20' + encodeURIComponent(coo.lat);
                }
            }

            if (posParam) {
                return 'https://dachs.ivoa.srcnet.skao.int/rucio/rucio/cone/form?__nevow_form__=genForm&hscs_pos=' + posParam + '&hscs_sr=' + encodeURIComponent(radiusDegrees * 60) + '&_FORMAT=VOTable&submit=Go';
            }
        },

        buildVizieRCSURL: function(vizCatId, target, radiusDegrees, options) {
            if (target && (typeof target  === "object")) {
                if ('ra' in target && 'dec' in target) {
                    var coo = new Coo(target.ra, target.dec, 7);

                    target = coo.format('s');
                }
            }

            var maxNbSources = 1e5;
            if (options && options.hasOwnProperty('limit') && Utils.isNumber(options.limit)) {
                maxNbSources = parseInt(options.limit);
            }

            let url = '/viz-bin/votable?-source=' + vizCatId + '&-c=' + encodeURIComponent(target)+ '&-out.max=' + maxNbSources + '&-c.rd=' + radiusDegrees;

            let colnames = options.colnames || [];
            // request the `s_region` column usually found in ObsCore tables
            if (!('s_region' in colnames)) {
                colnames.push('s_region')
            }

            // request the `s_fov` column usually found in ObsCore tables
            if (!('s_fov' in colnames)) {
                colnames.push('s_fov')
            }

            for (var col of colnames) {
                url = url + '&-out.add=' + col;
            }

            // One url per mirror, queried in that order
            return URLBuilder.VIZIER_MIRRORS.map((mirror) => mirror + url);
            //return 'https://vizier.unistra.fr/viz-bin/conesearch/' + vizCatId + '?ra=' + target.ra + '&dec=' + target.dec + '&sr=' + radiusDegrees;
        },

        buildSkyBotCSURL: function(ra, dec, radius, epoch, queryOptions) {
            var url = 'http://vo.imcce.fr/webservices/skybot/skybotconesearch_query.php?-from=AladinLite';
            url += '&RA=' + encodeURIComponent(ra);
            url += '&DEC=' + encodeURIComponent(dec);
            url += '&SR=' + encodeURIComponent(radius);
            url += '&EPOCH=' + encodeURIComponent(epoch);

            if (queryOptions) {
                for (var key in queryOptions) {
                    if (queryOptions.hasOwnProperty(key)) {
                            url += '&' + key + '=' + encodeURIComponent(queryOptions[key]);
                    }
                }
            }

            return url;
        }
    };

    return URLBuilder;
    
})();

