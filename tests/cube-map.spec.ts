import { test, expect } from '@playwright/test';
import { openGalacticCube } from './galactic-cube';

test('a Galactic HiPS3D tile stays at the same sky position after a frame change', async ({ page }) => {
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await openGalacticCube(page);
    for (const frame of ['gal', 'icrs', 'gal']) {
        await page.evaluate(frame => {
            window.aladin.setFrame(frame);
            window.aladin.view.requestRedraw();
        }, frame);
        await expect.poll(() => page.evaluate(() => {
            const v = window.aladin.view;
            // Read in the same frame as the draw, even when idle.
            v.needRedraw = true;
            v.redrawFrame();
            const canvas = v.wasm.canvas();
            const gl = canvas.getContext('webgl2');
            const rgba = new Uint8Array(4);
            gl.readPixels(canvas.width / 2, canvas.height / 2, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
            return [v.cooFrame.label.toLowerCase(), Math.abs(rgba[0] - 255 * 35 / 40) <= 3];
        })).toEqual([frame, true]);
    }
    expect(errors).toEqual([]);
});
