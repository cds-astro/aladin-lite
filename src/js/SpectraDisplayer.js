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

import { ActionButton } from "./gui/Widgets/ActionButton";
import { Input } from "./gui/Widgets/Input";
import { Utils } from "./Utils";
import { DOMElement } from "./gui/Widgets/Widget";
import { PersistantCircleSelect } from "./FiniteStateMachine/PersistantCircleSelection";
import { TogglerActionButton } from "./gui/Button/Toggler";

// Icon assets
import HomeIconUrl from '../../assets/icons/maximize.svg';
import LockerIconUrl from '../../assets/icons/locker.svg';
/******************************************************************************
 * Aladin Lite project
 *
 * File SpectraDisplayer.js
 *
 *
 * Author: Matthieu Baumann [CDS, matthieu.baumann@astro.unistra.fr]
 *
 *****************************************************************************/

export class SpectraDisplayer extends DOMElement {
    static UNIT = {
        FREQUENCY: {
            label: "f",
            units: [
                { unit: "THz", factor: 1e12 },
                { unit: "GHz", factor: 1e9 },
                { unit: "MHz", factor: 1e6 },
                { unit: "kHz", factor: 1e3 },
                { unit: "Hz",  factor: 1 }
            ]
        },
        WAVELENGTH: {
            label: "λ",
            units: [
                { unit: "km", factor: 1e3 },
                { unit: "m", factor: 1 },
                { unit: "mm", factor: 1e-3 },
                { unit: "μm", factor: 1e-6 },
                { unit: "nm", factor: 1e-9 },
                { unit: "Å", factor: 1e-10 },
                { unit: "pm", factor: 1e-12 },
            ]
        },
        VELOCITY: {
            label: "v",
            units: [
                { unit: "km/s", factor: 1e3 },
                { unit: "m/s", factor: 1 },
                { unit: "mm/s", factor: 1e-3 },
                { unit: "μm/s", factor: 1e-6 },
                { unit: "nm/s", factor: 1e-9 },
                { unit: "pm/s", factor: 1e-12 },
            ]
        },
        TIME: {
            label: "t",
            units: [
                { unit: "d", factor: 86400e3 },
                { unit: "h", factor: 3600e3 },
                { unit: "m", factor: 60e3 },
                { unit: "s", factor: 1e3 },
                { unit: "ms", factor: 1 },
            ]
        },
        convertFrequency: function(freq, options) {
            const SPEED_OF_LIGHT = 299792458.0;

            let unit = options && options.unit;

            let value;
            if (unit === SpectraDisplayer.UNIT.WAVELENGTH) {
                value = SPEED_OF_LIGHT / freq;
            } else if (unit === SpectraDisplayer.UNIT.VELOCITY) {
                // A velocity is given in "m/s"
                const restFreq = options && options.restFreq;
                if (!restFreq) {
                    throw 'When giving a velocity, a rest frequency must be given as well for computing the frequency to query the HiPS'
                }

                value = SPEED_OF_LIGHT * (1.0 - freq / restFreq)
            } else if (unit === SpectraDisplayer.UNIT.TIME) {
                // Origine du MJD : 17 novembre 1858 à 00:00:00 UTC
                const MJD_EPOCH = Date.UTC(1858, 10, 17);
                const timestamp = MJD_EPOCH + freq * 86400000;

                value = timestamp;
            } else {
                // unit is "Hz"
                value = freq;
            }

            return value;
        },
        convertPrecisionFrequency: function(prec, freq, options) {
            const SPEED_OF_LIGHT = 299792458.0;

            let unit = options && options.unit;

            let value;
            if (unit === SpectraDisplayer.UNIT.WAVELENGTH) {
                value = SPEED_OF_LIGHT * prec / (freq * freq);
            } else if (unit === SpectraDisplayer.UNIT.VELOCITY) {
                // A velocity is given in "m/s"
                const restFreq = options && options.restFreq;
                if (!restFreq) {
                    throw 'When giving a velocity, a rest frequency must be given as well for computing the frequency to query the HiPS'
                }

                value = prec * SPEED_OF_LIGHT / restFreq
            } else {
                // unit is "Hz"
                value = prec;
            }

            return value;
        }
    };

    updateCanvas() {
        this.divNode.querySelectorAll("canvas").forEach(canvas => {
            canvas.width = this.view.aladin.aladinDiv.getBoundingClientRect().width
        });
    }

    isShowingFreqUnit() {
        return this.unit === SpectraDisplayer.UNIT.FREQUENCY || this.unit === SpectraDisplayer.UNIT.TIME ;
    }

    getFrequencyResolution() {
        return this.data.dfreq;
    }

    constructor(view, options) {
        super()

        let createPlotCanvas = (name) => {
            const canvas = document.createElement("canvas");
            canvas.classList.add(name);
            canvas.width = this.width;
            canvas.height = this.view.aladin.aladinDiv.getBoundingClientRect().height;
            canvas.style.position = "absolute"
            canvas.style.top = 0;
            canvas.style.left = 0;

            this.view.aladinDiv.appendChild(canvas); 
            return canvas;
        };

        this.view = view;

        this.data = undefined;
        this.scaleX = undefined;
        this.scaleY = undefined;
        this.height = options && options.height || 250;
        this.width = options && options.width || view.aladin.aladinDiv.getBoundingClientRect().width;
        this.minY = undefined;
        this.maxY = undefined;
        this.enabled = true;
        this.lineWidth = 2;

        // One canvas for the spectra
        this.canvas = createPlotCanvas("spectra-line");
        this.ctx = this.canvas.getContext("2d");
        // One canvas for the mouse hover spectral line
        const canvasCursor = createPlotCanvas('spectra-cursor')
        canvasCursor.style.pointerEvents = "none"
        this.ctxCursor = canvasCursor.getContext("2d");
        // One canvas for text
        const canvasLabels = createPlotCanvas('spectra-labels')
        canvasLabels.style.pointerEvents = "none"
        this.ctxLabels = canvasLabels.getContext("2d");

        let self = this;
        // a selector for choosing the unit
        let unitSelector = new Input({
            label: "Unit:",
            name: "unit selector",
            value: "f",
            type: 'select',
            classList: ['aladin-spectra-unit'],
            options: [
                SpectraDisplayer.UNIT.FREQUENCY.label,
                SpectraDisplayer.UNIT.WAVELENGTH.label,
                SpectraDisplayer.UNIT.VELOCITY.label,
            ],
            tooltip: {
                aladin: view.aladin,
                global: true,
                content: `Unit: Hz, m or km/s`,
            },
            change: (e) => {
                let label = e.target.value;

                let prevUnit = self.unit;

                if (label === SpectraDisplayer.UNIT.FREQUENCY.label) {
                    self.unit = SpectraDisplayer.UNIT.FREQUENCY
                } else if (label === SpectraDisplayer.UNIT.WAVELENGTH.label) {
                    self.unit = SpectraDisplayer.UNIT.WAVELENGTH
                } else {
                    self.unit = SpectraDisplayer.UNIT.VELOCITY
                }

                if (prevUnit === SpectraDisplayer.UNIT.FREQUENCY) {
                    self.data.values.reverse();
                } else if (prevUnit === SpectraDisplayer.UNIT.WAVELENGTH && self.unit === SpectraDisplayer.UNIT.FREQUENCY) {
                    self.data.values.reverse();
                } else if (prevUnit === SpectraDisplayer.UNIT.VELOCITY && self.unit === SpectraDisplayer.UNIT.FREQUENCY) {
                    self.data.values.reverse();
                }

                self._redraw();
            },
        })

        let autoCenterBtn = new ActionButton({
            size: 'small',
            icon: {
                url: HomeIconUrl
            },
            tooltip: {
                aladin: view.aladin,
                global: true,
                content: `Auto scale to fit window height`,
            },
            classList: ['aladin-spectra-home'],
            action(e) {
                self.resetScale()
                self._redraw();
            }
        })

        this.snapped = true;
        let snapDistance = 20*20;

        let snapProberBtn = new TogglerActionButton({
            size: 'small',
            toggled: true,
            classList: ['snap-prober'],
            icon: {
                url: LockerIconUrl
            },
            tooltip: {
                aladin: view.aladin,
                global: true,
                content: "Snap the spectral prober",
            },
            on(e) {
                self.snapped = true;
                self.circleSelector.setColor(aladin.defaultColor);
                self.setCursorCenter(self.view.viewCenter)
                snapDistance = 40*40;
            },
            off(e) {
                self.snapped = false;
                self.circleSelector.setColor('red');
                snapDistance = 20*20;
            }
        })

        this.circleSelector = new PersistantCircleSelect({
            x: view.width * .5,
            y: view.height * .5,
            color: aladin.defaultColor,
            radius: 0.0,
            callback: () => {
                self.enableInteraction();
            },
            resizeCallback: (circle) => {
                self.disableInteraction();

                self.view.wasm.setSpectraDisplayerRadius(circle.r);
                self.view.requestRedraw();
            },
            movingCallback: (circle) => {
                self.disableInteraction();

                // snap it if near the view center
                const screenViewCenter = {
                    x: self.view.width * .5,
                    y: self.view.height * .5,
                };

                const dx = self.view.xy.x - screenViewCenter.x;
                const dy = self.view.xy.y - screenViewCenter.y;

                if (!self.snapped && dx*dx + dy*dy <= snapDistance) {
                    self.circleSelector.setColor(aladin.defaultColor);

                    self.snapped = true;
                    snapProberBtn.toggle()

                    snapDistance = 40*40;
                } else if (self.snapped && dx*dx + dy*dy > snapDistance) {
                    self.circleSelector.setColor('red');

                    self.snapped = false;
                    snapProberBtn.toggle()

                    snapDistance = 20*20;
                }

                let center;
                if (!self.snapped) {
                    let [ra, dec] = self.view.wasm.viewToICRSCooSys(circle.lon, circle.lat);
                    center = {ra, dec};
                } else {
                    center = self.view.viewCenter;
                }

                self.setCursorCenter(center)
            }
        }, view);

        let divNode = document.createElement("div");
        //divNode.style.width = this.width + "px";
        divNode.style.height = this.height + "px";
        divNode.classList.add("aladin-spectra-displayer")

        divNode.appendChild(this.canvas)
        divNode.appendChild(canvasCursor)
        divNode.appendChild(canvasLabels)
        divNode.appendChild(unitSelector.element())
        divNode.appendChild(autoCenterBtn.element())
        divNode.appendChild(snapProberBtn.element())

        this.divNode = divNode;

        //let statusBar = this.view.aladin.statusBar;
        this.view.viewDiv.appendChild(
            divNode,
        )

        this.needsRedraw = true;
        this.defineEventListeners()

        this.hips3DList = new Map();

        this.view.wasm.setSpectraDisplayerCenter(this.view.viewCenter.ra, this.view.viewCenter.dec);
    }

    defineEventListeners() {
        this.lastMouse = { x: 0, y: 0 };
        this.dragging = false;

        let canvas = this.canvas;

        let self = this;

        let mouseDownTime = 0;
        let mouseDownPos = { x: 0, y: 0 };
        const CLICK_TIME_THRESHOLD = 250;  // ms
        const CLICK_MOVE_THRESHOLD = 5;    // pixels


        Utils.on(canvas, 'dblclick', (e) => {
            const mousePos = Utils.relMouseCoords(e);

            if (this._isPointerOnSpectraArea(mousePos) || this._isPointerOnCursor(mousePos)) {
                // Catch the event and consume it
                e.preventDefault();
                e.stopPropagation();
            }
        })

        Utils.on(canvas, 'mousedown touchstart', (e) => {
            const mousePos = Utils.relMouseCoords(e);
            if (this._isPointerOnSpectraArea(mousePos)) {
                // For click handling
                mouseDownTime = Date.now();
                // Save the down absolute mouse position
                mouseDownPos = { x: e.clientX, y: e.clientY };

                this.lastMouse = mousePos;
                this.dragging = true;
            } else if (this._isPointerOnCursor(mousePos)) {
                this.lastMouse = mousePos;
                this.dragging = true;
            }

            if (this.dragging) {
                this.view.setCursor('grabbing');
                // the event has been consumed by the widget
                e.preventDefault();
                e.stopPropagation();
            }
        });

        /// Hovering the spectral interactive zone
        Utils.on(this.view.viewDiv, 'mousemove touchmove', (e) => {
            if (this.dragging || this.view.dragging)
                return;

            // Get the relative position of the mouse of the canvas
            const rect = canvas.getBoundingClientRect();
            const mousePos = {
                x: e.clientX - rect.left,
                y: e.clientY - rect.top
            }

            this.lastMouse = mousePos;

            if (this._isPointerOnSpectraArea(mousePos) || this._isPointerOnCursor(mousePos)) {
                this.view.setCursor("grab")
                self.lineWidth = 4;
                self._redraw()
            } else {
                self.lineWidth = 2;
                self._redraw()
            }
        })

        /// Dragging the view when the mouse move
        Utils.on(this.view.viewDiv, 'mousemove touchmove', (e) => {
            if (!this.dragging) {
                return;
            }

            self.lineWidth = 4;
            self._redraw()

            this.view.setCursor('grabbing');

            const mx = e.clientX;
            const my = Utils.relMouseCoords(e).y;

            // is dragged
            let dx = (mx - this.lastMouse.x) / this.scaleX;
            if (dx != 0) {
                //canvas.style.cursor = 'grabbing';
                // Set the frequency

                // look where we are in the freq range
                let f;
                let df = self.data.dfreq * 0.5;
                let f0 = self.data.freq;

                if (this.unit === SpectraDisplayer.UNIT.FREQUENCY) {
                    f = f0 - dx * df;
                } else if (this.unit === SpectraDisplayer.UNIT.TIME) {
                    f = f0 - 2.0 * dx * df;
                } else {
                    f = f0 + dx * df;
                }

                self.hips.setFrequency({
                    value: f,
                    unit: 'Hz'
                })
                
                this.lastMouse = { x: mx, y: my };

                self.view.requestRedraw();
            }

            e.preventDefault();
            e.stopPropagation();
        });


        /// Stop the dragging action when the mouse leave the full div or the user release the mouse
        Utils.on(document, 'mouseleave mouseup touchend', (e) => {
            this.dragging = false;
        });

        /// Click on the spectra
        Utils.on(this.view.viewDiv, 'mouseup touchend', (e) => {
            this.view.setCursor("default");

            //let mouseXY = Utils.relMouseCoords(e);
            const mouseXY = {x: e.clientX, y: e.clientY};

            const timeDiff = Date.now() - mouseDownTime;
            const dx = mouseXY.x - mouseDownPos.x;
            const dy = mouseXY.y - mouseDownPos.y;

            const dist = Math.sqrt(dx * dx + dy * dy)
            if (timeDiff < CLICK_TIME_THRESHOLD && dist < CLICK_MOVE_THRESHOLD) {
                // Custom click detected
                const rect = canvas.getBoundingClientRect();
                let dx = (mouseXY.x - rect.width * 0.5) / this.scaleX;

                if (dx != 0) {
                    // Set the frequency
                    // look where we are in the freq range
                    let f;
                    let df = self.data.dfreq * 0.5;
                    let f0 = self.data.freq;

                    if (this.unit === SpectraDisplayer.UNIT.FREQUENCY) {
                        f = f0 + dx * df;
                    } else if (this.unit === SpectraDisplayer.UNIT.TIME) {
                        f = f0 + 2.0 * dx * df;
                    } else {
                        f = f0 - dx * df;
                    }
                    if (this.unit === SpectraDisplayer.UNIT.TIME) {
                        self.hips.setTime(f, {
                            format: 'us'
                        })
                    } else {
                        self.hips.setFrequency({
                            value: f,
                            unit: 'Hz'
                        })
                    }
                    
                }

                this.lastMouse = mouseXY;
            }
        });

        let zoomFinishedTimeout, prevCursor;
        Utils.on(canvas, 'wheel', (e) => {
            const mousePos = Utils.relMouseCoords(e);
            
            // Can be in the spectral area
            if (this._isPointerOnSpectraArea(mousePos) || zoomFinishedTimeout) {
                const normalizedDelta = e.deltaY && Utils.normalizeWheel(e) || e.detail || (-e.wheelDelta);
                let cursor = (normalizedDelta > 0) ? 'zoom-out' : 'zoom-in';
                if (!zoomFinishedTimeout) {
                    prevCursor = this.view.getCursor();
                }

                this.view.setCursor(cursor);

                if (zoomFinishedTimeout) {
                    clearTimeout(zoomFinishedTimeout)
                }

                zoomFinishedTimeout = setTimeout(() => {
                    this.view.setCursor(prevCursor)
                    zoomFinishedTimeout = null;
                }, 500);

                // Set the frequency resolution
                const curFreqRes = this.getFrequencyResolution();
                let nextFreqResolution = curFreqRes + curFreqRes * Math.sign(normalizedDelta) * 0.1;

                if (nextFreqResolution <= this._lowestResolution()) {
                    console.log(nextFreqResolution)
                    this.view.wasm.setFreqResolution(nextFreqResolution)
                    this.view.requestRedraw()
                }
                
                // Consume the event
                e.preventDefault()
                e.stopPropagation()
            }
        });
    }

    /// Return if the pointer is on the spectra's interactible zone
    /// mousePos has to be given in coo relative to the canvas DOM object
    _isPointerOnSpectraArea(mousePos) {
        const mx = mousePos.x;
        const my = mousePos.y;
        if (!this.data) {
            return false;
        }

        let v = this.data.values[Math.round(mx / this.scaleX)]
        v = this.height - (v - this.minY) * this.scaleY

        if (!v) {
            v = 0.25 * this.height;
        }

        return my >= Math.min(v, 0.25 * this.height)
    }

    /// Return true if the pointer is on the spectral cursor (central vertical bar)
    /// mousePos has to be given in coo relative to the canvas DOM object
    _isPointerOnCursor(mousePos) {
        if (!this.data) {
            return false;
        }

        // Check if the click is next to the central bar
        // Draw the vertical line that can be grabed to move the slice
        this.ctx.beginPath();
        this.ctx.lineWidth = 50;

        const numSamples = this.data.values.length
        this.ctx.moveTo(this.scaleX * numSamples / 2, this.height);
        this.ctx.lineTo(this.scaleX * numSamples / 2, this.height - (this.maxY - this.minY) * this.scaleY);

        return this.ctx.isPointInStroke(mousePos.x, mousePos.y)
    }

    _hide() {
        if (this.isHidden) {
            return;
        }

        this.circleSelector._hide();
        this.view.wasm.hideSpectraDisplayer();

        this.divNode.style.display = "none";
        this.isHidden = true;
    }

    _show() {
        if (!this.isHidden) {
            return;
        }

        this.circleSelector._show();
        this.view.wasm.showSpectraDisplayer();

        this.divNode.style.display = "block";
        this.isHidden = false;
    }

    _angularSizeDistDeg(order) {
        const twoPowerOrder = 2**(order);
        const f = this.hips.tileSize * twoPowerOrder;
        return (360.0 / (2.0 * Math.PI)) * Math.sqrt(4.0 * Math.PI / (12.0 * f * f))
    }

    _lowestResolution() {
        let q_order = this.hips.minOrderAxis2 + Math.log2(this.hips.tileDepth);

        if (this.unit === SpectraDisplayer.UNIT.TIME) {
            return 2**(62 - q_order);
        } else {
            return this.data.freq * (10.0**(56.0 / (2**q_order)) - 1.0);
        }
    }

    attachHiPS3D(hips) {
        // remove the callback from the last hips if there is
        if (this.spectraUpdateCallback) {
            window.removeEventListener("spectra", this.spectraUpdateCallback)
        }

        // store new references to the new hips
        this.hips = hips;
        if (hips.dataproductType === "time-cube") {
            this.unit = SpectraDisplayer.UNIT.TIME;
        } else {
            this.unit = SpectraDisplayer.UNIT.FREQUENCY;
        }

        this.view.wasm.attachHiPS3D(hips && hips.layer);

        // The circle radius is changed so that one cell is taken into account in the spectra computation.
        
        let angularSizeDeg = this._angularSizeDistDeg(hips.maxOrder);
        this.circleSelector.setRadius(angularSizeDeg * 0.25)
        this.view.wasm.setSpectraDisplayerRadius(angularSizeDeg * 0.25)
        
        this.view.requestRedraw();

        if (hips) {
            this.spectraUpdateCallback = (event) => {
                let data = event.detail;
                this.data = data;

                if (this.unit !== SpectraDisplayer.UNIT.FREQUENCY && this.unit !== SpectraDisplayer.UNIT.TIME) {
                    this.data.values.reverse();
                }

                this._redraw();
            };

            window.addEventListener("spectra", this.spectraUpdateCallback);

            this.resetScale();
            this._show()
        }
    }

    draw() {
        if (this.needsRedraw) {
            this._redraw()
        }

        const isInteracting = this.isInteracting();

        if (isInteracting) {
            this.disableInteraction()
        } else {
            this.enableInteraction()
        }

        this.circleSelector.draw();

        this.needsRedraw = false;
    }

    isInteracting() {
        return this.circleSelector.isInteracting()
    }

    start(coo) {
        this.circleSelector.start(coo)
    }

    requestRedraw() {
        this.needsRedraw = true;
    }

    setCursorCenter(center) {
        this.circleSelector.setCenter(center.ra, center.dec);
        this.view.wasm.setSpectraDisplayerCenter(center.ra, center.dec);
    }

    // When changing the HiPS format, a scale reset is necessary
    resetScale() {
        this.minY = undefined;
        this.maxY = undefined;
    }

    enableInteraction() {
        this.enabled = true;
        this.divNode.style.pointerEvents = "auto"
    }

    disableInteraction() {
        this.enabled = false;
        this.divNode.style.pointerEvents = "none"
    }

    _redraw(options) {
        if (!this.data)
            return;

        const values = this.data.values;

        let len = values.length;

        // Clear previous drawing
        let w = this.view.aladin.aladinDiv.getBoundingClientRect().width;

        this.ctx.clearRect(0, 0, w, this.height);

        // Find min and max for scaling
        let valuesWithNoNans = values.filter(v=>Number.isFinite(v) & v !== 0.0);

        this.minY = Math.min(...valuesWithNoNans)
        this.maxY = Math.max(...valuesWithNoNans)

        if (valuesWithNoNans.length === 1) {
            this.minY = 0.0;
        }

        this.scaleX = w / (len - 1);
        this.scaleY = (this.maxY - this.minY === 0) ? 1 : this.height / (this.maxY - this.minY);

        this._redrawSpectra(options)

        // Draw the vertical line that can be grabed to move the slice
        this.ctx.beginPath();
        this.ctx.moveTo(this.scaleX * len / 2, this.height);
        this.ctx.lineTo(this.scaleX * len / 2, this.height - (this.maxY - this.minY) * this.scaleY);
        this.ctx.strokeStyle = this.view.aladin.defaultColor;
        this.ctx.lineWidth = 3;
        this.ctx.stroke();

        this.ctxCursor.clearRect(0, 0, w, this.height);

        const showHover = this.lastMouse && this.lastMouse.x >= 0 && this.lastMouse.x <= w
            && Math.round(this.lastMouse.x / this.scaleX) < this.data.freqs.length;
        if (showHover) {
            this.ctxCursor.beginPath();
            this.ctxCursor.moveTo(this.lastMouse.x, this.height);
            let v = this.data.values[Math.round(this.lastMouse.x / this.scaleX)]
            v = this.height - (v - this.minY) * this.scaleY;
            this.ctxCursor.lineTo(this.lastMouse.x, v);
            this.ctxCursor.strokeStyle = "yellow";
            this.ctxCursor.lineWidth = 3;
            this.ctxCursor.stroke()
        }

        this._redrawLabels(showHover)
    }

    _redrawLabels(showHover) {
        let self = this;
        let dv2String = (freq, precision) => {
            if (self.unit === SpectraDisplayer.UNIT.TIME) {
                let us = freq;
                const totalSeconds = us / 1e6;

                const days = Math.floor(totalSeconds / (3600 * 24));
                const hours = Math.floor((totalSeconds - days * (3600 * 24)) / 3600);
                const minutes = Math.floor((totalSeconds % 3600) / 60);
                const seconds = totalSeconds % 60;

                let result = "";
                let exit = 0;
                if (days) {
                    result += `${days}D`;
                    exit++;
                }
                if (hours) {
                    result += `${hours}H`;
                    exit++;
                }
                if (exit == 2)
                    return result;

                if (minutes) {
                    result += `${minutes}M`;
                    exit++;
                }
                if (exit == 2)
                    return result;

                if (seconds || (!hours && !minutes)) {
                    result += `${seconds.toFixed(3)}S`;
                }

                return result;
            }

            let units = self.unit.units;

            let x = SpectraDisplayer.UNIT.convertFrequency(
                freq,
                {
                    unit: self.unit,
                    restFreq: self.hips.obsRestFreq
                }
            )

            let dx = SpectraDisplayer.UNIT.convertPrecisionFrequency(
                precision,
                freq,
                {
                    unit: self.unit,
                    restFreq: self.hips.obsRestFreq
                }
            )

            for (const { unit, factor } of units) {
                const value = x / factor;
                const precisionInUnit = dx / factor;
            
                if (Math.abs(value) >= 1 || unit === units[units.length - 1].unit) {
                    // Calculate number of decimal places needed to show the given precision
                    const decimals = Math.min(8, Math.max(0, Math.ceil(-Math.log10(precisionInUnit))));
                    return value.toFixed(decimals) + " " + unit;
                }
            }
        }
        let v2String = (freq, precision) => {
            if (self.unit === SpectraDisplayer.UNIT.TIME) {
                let mjd = (freq / 86400000000.0) - 2400000.5;
                const MJD_EPOCH = Date.UTC(1858, 10, 17);
                const timestamp = MJD_EPOCH + mjd * 86400000;

                return new Date(timestamp).toISOString();
            }

            let units = self.unit.units;

            let x = SpectraDisplayer.UNIT.convertFrequency(
                freq,
                {
                    unit: self.unit,
                    restFreq: self.hips.obsRestFreq
                }
            )

            let dx = SpectraDisplayer.UNIT.convertPrecisionFrequency(
                precision,
                freq,
                {
                    unit: self.unit,
                    restFreq: self.hips.obsRestFreq
                }
            )

            for (const { unit, factor } of units) {
                const value = x / factor;
                const precisionInUnit = dx / factor;
            
                if (Math.abs(value) >= 1 || unit === units[units.length - 1].unit) {
                    // Calculate number of decimal places needed to show the given precision
                    const decimals = Math.min(8, Math.max(0, Math.ceil(-Math.log10(precisionInUnit))));
                    return value.toFixed(decimals) + " " + unit;
                }
            }
        }

        let w = this.view.aladin.aladinDiv.getBoundingClientRect().width;

        // Clear previous drawing
        this.ctxLabels.clearRect(0, 0, w, this.height);

        let drawLabel = (ctx, str, x, y, strokeStyle, font, fillStyle) => {
            ctx.strokeStyle = strokeStyle;       // contour color
            ctx.lineWidth = 3;
            ctx.strokeText(str, x, y);

            ctx.fillStyle = fillStyle;
            ctx.font = font
            ctx.fillText(str, x, y);
        };

        // Draw the min and max frequencies
        this.ctxLabels.font = "20px monospace"; // You can also use "Courier New", "Consolas", etc.
        this.ctxLabels.fillStyle = "lightgreen";
        this.ctxLabels.textBaseline = "middle"; // Vertically centered

        // min window freq
        this.ctxLabels.textAlign = "left"; // Horizontally centered
        let fmin = v2String(this.data.freqMin, this.data.freqs[1] - this.data.freqs[0]);
        let fmax = v2String(this.data.freqMax, this.data.freqs[this.data.freqs.length - 1] - this.data.freqs[this.data.freqs.length - 2]);
        
        drawLabel(
            this.ctxLabels,
            this.unit === SpectraDisplayer.UNIT.FREQUENCY || this.unit === SpectraDisplayer.UNIT.TIME ? fmin : fmax,
            0,
            this.height - 60,
            'black',
            '20px monospace',
            'lightgreen'
        )

        // max window freq
        this.ctxLabels.textAlign = "right"; // Horizontally centered
        drawLabel(
            this.ctxLabels,
            this.unit === SpectraDisplayer.UNIT.FREQUENCY || this.unit === SpectraDisplayer.UNIT.TIME ? fmax : fmin,
            w,
            this.height - 60,
            'black',
            '20px monospace',
            'lightgreen'
        )

        // current window freq
        this.ctxLabels.textAlign = "center"; // Horizontally centered
        
        // Draw the label of the cursor current frequency
        drawLabel(
            this.ctxLabels,
            v2String(this.data.freq, this.data.dfreq),
            w / 2,
            this.height - 10,
            'black',
            '20px monospace',
            this.view.aladin.defaultColor
        )

        this.ctxLabels.textAlign = "center"; // Horizontally centered
        
        // Draw the label of the cursor current frequency
        drawLabel(
            this.ctxLabels,
            '[' + dv2String(this.data.dfreq, this.data.dfreq * 1e-3) + ']',
            w / 2,
            this.height - 60,
            'black',
            '20px monospace',
            this.view.aladin.defaultColor
        )

        // A resize can leave the pointer outside the new axis. Keep the
        // fixed labels, but do not attempt to format an invalid date.
        if (!showHover) return;

        // Draw the hovered frequency
        const sampleIndex = Math.round(this.lastMouse.x / this.scaleX);
        // Wavelength and velocity display the samples in descending frequency order.
        const frequencyIndex = this.isShowingFreqUnit()
            ? sampleIndex
            : this.data.freqs.length - 1 - sampleIndex;
        const mouseFreq = this.data.freqs[frequencyIndex];
        this.ctxLabels.textAlign = "left"; // Horizontally centered

        drawLabel(
            this.ctxLabels,
            v2String(mouseFreq, this.data.freqs[1] - this.data.freqs[0]),
            0,
            this.height - 100,
            'black',
            '20px monospace',
            'yellow'
        )

        // Write the real value
        let v = this.data.values[sampleIndex]

        // Truncate it for displaying purpose to 10^(-5)
        const factor = 100000; // 10^5
        v = Math.trunc(v * factor) / factor;

        // Display the value on top of the spectra
        let y = this.height - (v - this.minY) * this.scaleY;

        // Add an offset to keep the value in the canvas' height
        if (y + 20.0 >= this.height) {
            y -= 20.0
        } else if (y - 20.0 <= 0) {
            y += 20.0
        }

        drawLabel(
            this.ctxLabels,
            v,
            this.lastMouse.x,
            y,
            'black',
            '20px monospace',
            'yellow'   
        )
    }

    _redrawSpectra(options) {
        let array = this.data.values;
        this.ctx.beginPath();
        this.ctx.lineWidth = this.lineWidth;

        let strokeStyle = (options && options.strokeStyle) || "red";
        this.ctx.strokeStyle = strokeStyle

        let prevY;
        let i = 0;
        let i1 = array.length;

        const freqIdxStart = this.data.freqIdxStart !== undefined && (this.isShowingFreqUnit() ? this.data.freqIdxStart : i1 - this.data.freqIdxEnd);
        const freqIdxEnd = this.data.freqIdxEnd !== undefined && (this.isShowingFreqUnit() ? this.data.freqIdxEnd : i1 - this.data.freqIdxStart);

        let spectraVertices = [];

        const lowValue = this.height - this.lineWidth * 0.5;

        spectraVertices.push([0, lowValue]);

        while (i < i1) {
            let y;
            let x = i * this.scaleX;

            const inValidDomain = freqIdxStart !== undefined && freqIdxEnd !== undefined && i >= freqIdxStart && i <= freqIdxEnd;

            if (inValidDomain) {
                const tileNotReceived = !Number.isFinite(array[i]);
                if (tileNotReceived) {
                    if (prevY !== lowValue) {
                        this.ctx.lineTo(x, prevY)
                        spectraVertices.push([x, prevY]);
                    }
                   
                    y = lowValue;
                    this.ctx.lineTo(x, y);

                    spectraVertices.push([x, y]);

                    // color orange
                    if (strokeStyle !== "orange") {
                        //this.ctx.lineTo(x, this.height)
                        strokeStyle = "orange"
                        this.ctx.stroke()

                        this.ctx.beginPath();
                        this.ctx.moveTo(x, y);
                        this.ctx.strokeStyle = strokeStyle
                    }
                } else {
                    if (prevY === lowValue) {
                        this.ctx.lineTo(x, prevY)
                        spectraVertices.push([x, prevY]);
                    }

                    // valid frequency, color green
                    if (strokeStyle !== "lightgreen") {
                        strokeStyle = "lightgreen"
                        this.ctx.stroke()

                        this.ctx.beginPath();
                        this.ctx.moveTo(x, prevY);
                        this.ctx.strokeStyle = strokeStyle
                    }

                    y = this.height - (array[i] - this.minY) * this.scaleY;

                    this.ctx.lineTo(x, y);
                    spectraVertices.push([x, y]);
                }
            } else {
                // frequency out of the survey coverage => color red
                if (strokeStyle !== "red") {
                    //this.ctx.lineTo(x, lowValue)
                    this.ctx.stroke()

                    this.ctx.beginPath();
                    strokeStyle = "red"
                    this.ctx.strokeStyle = strokeStyle
                }

                y = lowValue;

                if (i === 0) {
                    this.ctx.moveTo(x, y);
                } else {
                    this.ctx.lineTo(x, y);
                }

                spectraVertices.push([x, y]);
            }

            i++;
            prevY = y;
        }

        this.ctx.stroke();

        // draw the polygon under the spectra
        if (spectraVertices.length > 0) {
            const numVertices = spectraVertices.length;
            spectraVertices.push([spectraVertices[numVertices - 1][0], this.height]);

            this.ctx.beginPath();
            this.ctx.fillStyle = '#90EE9077';
            this.ctx.moveTo(spectraVertices[0][0], spectraVertices[0][1]);
            for (let i = 1; i < spectraVertices.length; i++) {
                this.ctx.lineTo(spectraVertices[i][0], spectraVertices[i][1]);
            }
            this.ctx.fill();

        }
        
    }
}
 