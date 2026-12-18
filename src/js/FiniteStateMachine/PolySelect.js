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

import { Utils } from "../Utils";

import { FSM } from "../FiniteStateMachine";
import { ActionButton } from "../gui/Widgets/ActionButton";
import { View } from "../View";
import finishIconUrl from '../../../assets/icons/finish.svg';
import { Selector } from "../Selector";

/******************************************************************************
 * Aladin Lite project
 * 
 * Class Selector
 * 
 * A selector
 * 
 * Author: Matthieu Baumann[CDS]
 * 
 *****************************************************************************/

export class PolySelect extends FSM {
    // constructor
    constructor(options, view) {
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

        let btn;
        let mouseout = (e) => {
            self.dispatch('mousemove', e);
        };

        let start = (params) => {
            const {callback} = params;
            this.callback = callback;
            // reset the coo
            this.coos = [];
        }

        let click = (params) => {
            const coo = Utils.relMouseCoords(params)
            const firstClick = this.coos.length === 0;
            if (firstClick) {
                // create a btn at the first click
                btn = ActionButton.createIconBtn({
                    position: {
                        left: coo.x,
                        top: coo.y,
                        aladin: view.aladin
                    },
                    cssStyle: {
                        zIndex: 100,
                    },
                    tooltip: {content: 'Finish the selection', position: {direction: 'bottom'}},
                    icon: {
                        size: 'medium',
                        url: finishIconUrl
                    },
                    action(e) {
                        e.stopPropagation();
                        e.preventDefault()

                        self.dispatch('finish');

                        // The click on the finish button does not reach the view,
                        // emit it at the button position (the first vertex)
                        const onClickFunction = view.aladin.callbacksByEventName['click'];
                        if (typeof onClickFunction === 'function') {
                            const pos = view.aladin.pix2world(coo.x, coo.y, 'icrs');
                            if (pos !== undefined) {
                                onClickFunction({ra: pos[0], dec: pos[1], x: coo.x, y: coo.y, isDragging: false});
                            }
                        }
                    }
                });

                btn.attachTo(view.aladin.aladinDiv);
            }

            this.coos.push(coo);

            view.requestRedraw();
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
            ctx.fillStyle = colorValue + '7f';
            ctx.strokeStyle = colorValue;
            ctx.lineWidth = options.lineWidth;

            ctx.beginPath();

            const startCoo = this.coos[0];
            ctx.moveTo(startCoo.x, startCoo.y);

            for (var i = 1; i < this.coos.length; i++) {
                ctx.lineTo(this.coos[i].x, this.coos[i].y);
            }

            if (this.moveCoo)
                ctx.lineTo(this.moveCoo.x, this.moveCoo.y);

            ctx.stroke();
            ctx.fill();
            ctx.restore();
        }

        let finish = () => {
            if(btn) {
                btn.remove();
            }

            if (this.coos.length <= 2) {
                console.warn("Invalid selection, please draw at least a 3 vertices polygon")

                view.mustClearCatalog = true;
                view.requestRedraw();
                this.dispatch("off")
                return;
            }

            // finish the selection
            let xMin = this.coos[0].x
            let yMin = this.coos[0].y
            let xMax = this.coos[0].x
            let yMax = this.coos[0].y
            for (var i = 1; i < this.coos.length; i++) {
                xMin = Math.min(xMin, this.coos[i].x)
                yMin = Math.min(yMin, this.coos[i].y)
                xMax = Math.max(xMax, this.coos[i].x)
                yMax = Math.max(yMax, this.coos[i].y)
            }

            let x = xMin;
            let y = yMin;
            let w = xMax - xMin;
            let h = yMax - yMin;

            let s = {
                vertices: this.coos,
                label: 'polygon',
                contains(s) {
                    let x = s.x;
                    let y = s.y;

                    let inside = false;
                    for (let i = 0, j = this.vertices.length - 1; i < this.vertices.length; j = i++) {
                        let xi = this.vertices[i].x, yi = this.vertices[i].y;
                        let xj = this.vertices[j].x, yj = this.vertices[j].y;
            
                        let intersect = ((yi > y) !== (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi);
                        if (intersect) inside = !inside;
                    }
                    return inside;
                },
                bbox() {
                    return {x, y, w, h}
                }
            };
            // Without a user callback, select the objects (this fires 'objectsSelected')
            if (typeof this.callback === 'function') {
                this.callback(s, Selector.getObjects(s, view));
            } else {
                view.selectObjects(s);
            }

            this.coos = [];

            // TODO execute general callback
            view.mustClearCatalog = true;
            view.requestRedraw();

            this.dispatch('off');
        };

        let fsm;
        let mousedown = click;
        let mouseup = click;

        // smartphone, tablet
        fsm = {
            state: 'off',
            transitions: {
                off: {
                    start,
                },
                start: {
                    mousedown
                },
                mousedown: {
                    //mouseout,
                    mousemove,
                    draw,
                },
                mouseout: {
                    start,
                    mousemove,
                },
                mousemove: {
                    draw,
                    mouseup,
                    finish
                },
                mouseup: {
                    mousedown,
                    finish,
                    draw,
                },
                draw: {
                    mouseup,
                    mouseout,
                    mousemove,
                    finish
                },
                finish: {
                    off
                }
            },
            view
        }

        super(fsm)
        let self = this;

        this.coos = [];
    };
}