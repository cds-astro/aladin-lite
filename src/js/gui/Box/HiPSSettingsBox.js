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
 * File gui/Box/HiPSSettingsBox.js
 *
 *
 * Author: Matthieu Baumann [CDS, matthieu.baumann@astro.unistra.fr]
 *
 *****************************************************************************/
import { Form } from "../Widgets/Form.js";
 import { Box } from "../Widgets/Box.js";
 import { ALEvent } from "../../events/ALEvent.js";
 import opacityIconUrl from '../../../../assets/icons/opacity.svg';
 import luminosityIconUrl from '../../../../assets/icons/brightness.svg';
 import colorIconUrl from '../../../../assets/icons/color.svg';
 import pixelHistIconUrl from '../../../../assets/icons/pixel_histogram.svg';
 import { RadioButton } from "../Widgets/Radio.js";
 import waveOnIconUrl from '../../../../assets/icons/wave-on.svg';
import { WidgetTogglerButton } from "../Button/Toggler.js";
 import { Layout } from "../Layout.js";
 import { Utils } from "../../Utils";
 import { ActionButton } from "../Widgets/ActionButton.js";

 export class HiPSSettingsBox extends Box {
     // Constructor
     constructor(aladin, options) {
        let self;

        let opt = {
            luminosity: {
                icon: {
                    size: 'small',
                    url: luminosityIconUrl
                },
                tooltip: {content: 'Contrast', position: {direction: 'bottom'}},
                action: (e) => {
                    const content = Layout.vertical([[self.selector, self.spectraBtn], self.luminositySettingsContent, resetLuminosityBtn]);
                    self.update({content})
                }
            },
            opacity: {
                icon: {
                    size: 'small',
                    url: opacityIconUrl
                },
                tooltip: {content: 'Opacity', position: {direction: 'bottom'}},
                action: (e) => {
                    const content = Layout.vertical([[self.selector, self.spectraBtn], self.opacitySettingsContent]);
                    self.update({content})
                }
            },
            colors: {
                icon: {
                    size: 'small',
                    url: colorIconUrl
                },
                tooltip: {content: 'Colormap', position: {direction: 'bottom'}},
                action: (e) => {
                    const content = Layout.vertical([[self.selector, self.spectraBtn], self.colorSettingsContent]);
                    self.update({content})
                }
            },
            pixel: {
                icon: {
                    size: 'small',
                    url: pixelHistIconUrl
                },
                tooltip: {content: 'Cutouts', position: {direction: 'bottom'}},
                action: (e) => {
                    const content = Layout.vertical([[self.selector, self.spectraBtn], self.pixelSettingsContent, resetCutsBtn]);
                    self.update({content})
                }
            },
            selected: 'opacity'
        };

        let selector = new RadioButton(opt, aladin);

        // Define the contents
        let opacitySettingsContent = new Form({
            type: 'group',
            subInputs: [
                {
                    label: 'opacity:',
                    tooltip: {content: 1.0, position: {direction: 'bottom'}},
                    name: 'opacity',
                    type: 'range',
                    min: 0.0,
                    max: 1.0,
                    value: 1.0,
                    change: (e, slider) => {
                        const opacity = +e.target.value;
                        self.options.layer.setOpacity(opacity)
                        slider.update({value: opacity, tooltip: {content: opacity.toFixed(2), position: {direction: 'bottom'}}})
                    }
                }
            ]
        })

        let luminositySettingsContent = new Form({
            subInputs: [
                {
                    label: 'brightness:',
                    tooltip: {content: 'brightness', position: {direction: 'right'}},
                    name: 'brightness',
                    type: 'range',
                    min: -1,
                    max: 1,
                    ticks: [0.0],
                    value: 0.0,
                    change: (e, slider) => {
                        const brightness = +e.target.value;
                        self.options.layer.setBrightness(brightness)
                        slider.update({value: brightness, tooltip: {content: `${brightness.toFixed(3)}`, position: {direction: 'right'}}})
                    }
                },
                {
                    label: 'saturation:',
                    tooltip: {content: 'saturation', position: {direction: 'right'}},
                    name: 'saturation',
                    type: 'range',
                    min: -1,
                    max: 1,
                    ticks: [0.0],
                    value: 0.0,
                    change: (e, slider) => {
                        const saturation = +e.target.value
                        self.options.layer.setSaturation(saturation)
                        slider.update({value: saturation, tooltip: {content: `${saturation.toFixed(3)}`, position: {direction: 'right'}}})
                    }
                },
                {
                    label: 'contrast:',
                    tooltip: {content: 'contrast', position: {direction: 'right'}},
                    name: 'contrast',
                    type: 'range',
                    min: -1,
                    max: 1,
                    ticks: [0.0],
                    value: 0.0,
                    change: (e, slider) => {
                        const contrast = +e.target.value
                        self.options.layer.setContrast(contrast)
                        slider.update({value: contrast, tooltip: {content: `${contrast.toFixed(3)}`, position: {direction: 'right'}}})
                    }
                },
                {
                    label: 'gamma:',
                    tooltip: {content: 'gamma', position: {direction: 'right'}},
                    name: 'gamma',
                    type: 'range',
                    min: 0.1,
                    max: 10.0,
                    ticks: [1.0],
                    value: 1.0,
                    change: (e, slider) => {
                        const gamma = +e.target.value
                        self.options.layer.setGamma(gamma)
                        slider.update({value: gamma, tooltip: {content: `${gamma.toFixed(3)}`, position: {direction: 'right'}}})
                    }
                },
            ]
        });
        let pixelSettingsContent = new Form({
            type: 'group',
            subInputs: [{
                label: 'format:',
                type: 'select',
                name: 'fmt',
                value: 'jpeg',
                options: ['jpeg'],
                change(e) {
                    if (self.options.layer.imgFormat !== e.target.value)
                        self.options.layer.setImageFormat(e.target.value);
                },
                tooltip: {content: 'Formats availables', position: {direction: 'bottom'}}
            },
            {
                label: 'stretch:',
                type: 'select',
                name: 'stretch',
                value: 'linear',
                options: ['sqrt', 'linear', 'asinh', 'pow2', 'log'],
                change(e) {
                    self.options.layer.setColormap(self.options.layer.getColormap(), {stretch: e.target.value});
                },
                tooltip: {content: 'stretch function', position: {direction: 'bottom'}}
            },
            {
                label: 'min cut:',
                type: 'number',
                tooltip: {content: 'Min cut', position: {direction: 'bottom'}},
                name: 'mincut',
                value: 0.0,
                change: (e) => {
                    let minCut = +e.target.value
                    self.options.layer.setCuts(minCut, self.options.layer.getCuts()[1])
                },
                cssStyle: { width: '7rem' }
            },
            {
                type: 'number',
                label: 'max cut:',
                tooltip: {content: 'Max cut', position: {direction: 'bottom'}},
                name: 'maxcut',
                value: 1.0,
                change: (e) => {
                    let maxCut = +e.target.value
                    self.options.layer.setCuts(self.options.layer.getCuts()[0], maxCut)
                },
                cssStyle: { width: '7rem' }
            }]
        }); 

        let resetLuminosityBtn = new ActionButton({
            content: 'Reset',
            tooltip: {content: 'Reset to the default values', position: {direction: 'bottom'}},
            action() {
                self.options.layer.setOptions({brightness: 0.0, saturation: 0.0, contrast: 0.0, gamma: 1.0})
            }
        });

        let resetCutsBtn = new ActionButton({
            content: 'Reset',
            tooltip: {content: 'Reset the cuts to their default values', position: {direction: 'bottom'}},
            action() {
                const layer = self.options.layer;
                if (layer.imgFormat === 'fits' || layer.imgFormat === 'fits.fz') {
                    layer.setCuts(layer.defaultFitsMinCut, layer.defaultFitsMaxCut)
                } else {
                    layer.setCuts(0.0, 255.0)
                }
            }
        });

        let colorSettingsContent = new Form({
            subInputs: [{
                    label: 'cmap:',
                    type: 'select',
                    name: 'cmap',
                    value: 'native',
                    options: aladin.getListOfColormaps(),
                    change: (e) => {
                        self.options.layer.setColormap(e.target.value)
                    },
                },
                {
                    label: 'reverse:',
                    type: 'checkbox',
                    name: 'reverse',
                    cssStyle: {
                        // so that it takes as much space as it can
                        flex: "0 0 1",
                    },
                    checked: false,
                    change: (e) => {
                        let checked = colorSettingsContent.getInput("reverse").checked
                        self.options.layer.setColormap(null, {reversed: checked})
                    }
                },
            ]
        });

        super({
            close: false,
            ...options,
            content: Layout.vertical([selector, opacitySettingsContent]),
        },
        aladin.aladinDiv)
        self = this;

        this.aladin = aladin;
        this._addListeners()

        this.selector = selector;
        this.opacitySettingsContent = opacitySettingsContent;
        this.colorSettingsContent = colorSettingsContent;
        this.pixelSettingsContent = pixelSettingsContent;
        this.luminositySettingsContent = luminositySettingsContent;
    }

    _update(layer) {
        let stretch = layer.stretch;
        let colormap = layer.getColormap();
        let reversed = layer.getReversed();

        let [minCut, maxCut] = layer.getCuts();
        if (Utils.isNumber(minCut)) {
            this.pixelSettingsContent.set('mincut', +minCut.toFixed(4))
        }
            
        if (Utils.isNumber(maxCut)) {
            this.pixelSettingsContent.set('maxcut', +maxCut.toFixed(4))
        }
            
        this.pixelSettingsContent.set('stretch', stretch)
        let fmtInput = this.pixelSettingsContent.getInput('fmt')
        fmtInput.innerHTML = '';

        if (layer.getAvailableFormats()) {

            for (const option of layer.getAvailableFormats()) {
                fmtInput.innerHTML += "<option>" + option + "</option>";
            }
            fmtInput.value = layer.imgFormat;
        }

            
        this.colorSettingsContent.set('cmap', colormap);
        this.colorSettingsContent.set('reverse', reversed);

        this.opacitySettingsContent.set('opacity', layer.getOpacity());
        this.luminositySettingsContent.set('brightness', layer.getBrightness());
        this.luminositySettingsContent.set('contrast', layer.getContrast());
        this.luminositySettingsContent.set('gamma', layer.getGamma());
        this.luminositySettingsContent.set('saturation', layer.getSaturation());
    }

    update(options) {
        if (options.layer) {
            let self = this;
            let layer = options.layer;
            if (layer.isSpectralCube && layer.isSpectralCube()) {
                let spectraDisplayer = self.aladin.view.spectraDisplayer;

                self.spectraBtn = new WidgetTogglerButton({
                    content: 'Spectra',
                    icon: {
                        size: 'small',
                        url: waveOnIconUrl
                    },
                    tooltip: {content: 'Show/hide spectra', position: {direction: 'bottom'}},
                    toggled: true,
                    enable: (o) => {
                        spectraDisplayer.attachHiPS3D(options.layer)
                    },
                    widget: spectraDisplayer
                });

                self.update({content: Layout.vertical([[self.selector, self.spectraBtn], self.opacitySettingsContent])})
            }

            this._update(options.layer)
        }

        super.update(options)
    }

    _addListeners() {
        ALEvent.LAYER_CHANGED.listenedBy(this.aladin.aladinDiv, (e) => {
            const hips = e.detail.layer;
            let selectedLayer = this.options.layer;

            if (selectedLayer && hips.layer === selectedLayer.layer) {
                this._update(hips)
            }
        });

        ALEvent.UPDATE_CMAP_LIST.listenedBy(this.aladin.aladinDiv, (e) => {
            let cmapSelector = this.colorSettingsContent.getInput('cmap');
            cmapSelector.update({options: this.aladin.getListOfColormaps()})
        });

        
    }
}
