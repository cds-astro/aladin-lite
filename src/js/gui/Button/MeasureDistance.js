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
 * File gui/Button/MeasureDistance.js
 *
 * A button entering a mode to measure the angular distance between two positions:
 * press the mouse, move it and release it to exit the mode
 *
 *****************************************************************************/

import { ActionButton } from "../Widgets/ActionButton.js";
import rulerIcon from '../../../../assets/icons/ruler.svg';
import { ALEvent } from "../../events/ALEvent.js";
import { View } from "../../View.js";
import { Angle } from "../../libs/astro/angle.js";

export class MeasureDistance extends ActionButton {
    // Constructor
    constructor(aladin) {
        let self;
        super({
            icon: {
                url: rulerIcon
            },
            classList: ['aladin-measure-control'],
            size: 'medium',
            tooltip: {
                content: 'Measure an angular distance:<br />press, move and release the mouse',
                position: { direction: 'top right' },
            },
            action(o) {
                if (self.measuring) {
                    aladin.view.selector.cancel();
                    return;
                }

                aladin.select('line', (line) => {
                    if (line.distance !== undefined && aladin.statusBar) {
                        aladin.statusBar.appendMessage({
                            id: 'measure',
                            message: 'Angular distance: ' + new Angle(line.distance, 2).format(),
                            duration: 4000,
                            type: 'info'
                        })
                    }
                });
                self.measuring = true;
            }
        })
        self = this;

        this.measuring = false;

        // the measuring mode is left when the line has been drawn or if another mode is chosen
        ALEvent.MODE.listenedBy(aladin.aladinDiv, e => {
            if (e.detail.mode !== View.SELECT) {
                this.measuring = false;
            }

            this.update({toggled: this.measuring})
        });
    }
}
