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

import { FSM } from "../FiniteStateMachine";
import { View } from "../View";
import { Utils } from "../Utils";
import { Angle } from "../libs/astro/angle";
/******************************************************************************
 * Aladin Lite project
 * 
 * Class Selector
 * 
 * A line selector, used for example by the sky distance measuring tool or to retrieve pixels along a line
 * 
 * Author: Matthieu Baumann[CDS]
 * 
 *****************************************************************************/

export class LineSelect extends FSM {
    // constructor
    constructor(options, view) {
        // angular distance in degrees between two screen positions, undefined if one is out of the projection
        let angularDist = (a, b) => {
            const lonlatA = view.aladin.pix2world(a.x, a.y);
            const lonlatB = view.aladin.pix2world(b.x, b.y);
            if (!lonlatA || !lonlatB) {
                return undefined;
            }

            return view.wasm.angularDist(lonlatA[0], lonlatA[1], lonlatB[0], lonlatB[1]);
        };

        // Off initial state
        let off = () => {   
            view.aladin.showReticle(true)
            view.setMode(View.PAN)
            view.setCursor('default');

            // in case of a mouseout we would like to erase the selection draw
            // in the canvas
            view.requestRedraw();

            view.aladin.removeStatusBarMessage('selector')
        }
        let mouseout = (e) => {
            self.dispatch('mousemove', e);
        };

        let start = (params) => {
            const {callback} = params;
            this.callback = callback;
            // reset the coo
            this.coos = [];
        }

        let mousedown = (e) => {
            const coo = Utils.relMouseCoords(e);

            this.coos.push(coo);
            // the line can be drawn before the first mousemove
            this.moveCoo = coo;
        };

        let mouseup = (e) => {
            const coo = Utils.relMouseCoords(e);

            this.coos.push(coo);
            self.dispatch('finish');
        };

        let mousemove = (e) => {
            const coo = Utils.relMouseCoords(e);
            this.moveCoo = coo;

            view.requestRedraw();
        };

        let draw = () => {
            let ctx = view.catalogCtx;
            
            // draw the selection
            ctx.save();
            let colorValue = (typeof options.color === 'function') ? options.color() : options.color;
            ctx.strokeStyle = colorValue;
            ctx.lineWidth = options.lineWidth;

            ctx.beginPath();

            const startCoo = this.coos[0];
            const endCoo = this.moveCoo;

            // Unproject the coordinates
            const lonlat1 = view.aladin.pix2world(endCoo.x, endCoo.y);
            const lonlat2 = view.aladin.pix2world(startCoo.x, startCoo.y);
            // one of the points is out of the projection
            if (!lonlat1 || !lonlat2) {
                ctx.restore();
                return;
            }
            let [lon1, lat1] = lonlat1;
            let [lon2, lat2] = lonlat2;

            let vertices = view.wasm.projectGreatCircleArc(lon1, lat1, lon2, lat2)

            for (var i = 0; i < vertices.length; i+=4) {
                ctx.moveTo(vertices[i], vertices[i+1]);
                ctx.lineTo(vertices[i+2], vertices[i+3]);
            }
            
            ctx.stroke();

            // write the angular distance next to the cursor
            const dist = view.wasm.angularDist(lon1, lat1, lon2, lat2);
            const label = new Angle(dist, 2).format();
            ctx.font = 'bold 14px monospace';
            ctx.lineWidth = 3;
            ctx.strokeStyle = 'black';
            ctx.fillStyle = colorValue;
            ctx.strokeText(label, endCoo.x + 10, endCoo.y - 10);
            ctx.fillText(label, endCoo.x + 10, endCoo.y - 10);

            ctx.restore();
        }

        let finish = () => {
            // finish the selection
            let s = {
                a: this.coos[0],
                b: this.coos[1],
                distance: angularDist(this.coos[0], this.coos[1]),
                label: 'line',
            };
            (typeof this.callback === 'function') && this.callback(s);

            this.coos = [];

            // TODO execute general callback
            view.requestRedraw();

            this.dispatch('off');
        };

        let fsm = {
            state: 'off',
            transitions: {
                off: {
                    start,
                },
                start: {
                    mousedown,
                    // allow to cancel before drawing the line
                    off,
                },
                mousedown: {
                    mousemove,
                    draw,
                },
                mouseout: {
                    start,
                    mousemove,
                    draw,
                },
                mousemove: {
                    draw,
                    mouseup,
                },
                draw: {
                    mouseout,
                    mousemove,
                    mouseup,
                },
                mouseup: {
                    finish
                },
                finish: {
                    off
                }
            },
            view
        };

        super(fsm)
        let self = this;

        this.coos = [];
    };
}