import { test, expect } from '@playwright/test';
import { openGalacticCube } from './galactic-cube';

test('the HiPS3D spectrum follows the survey grid with an ICRS target', async ({ page }) => {
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await openGalacticCube(page);
    await expect.poll(() => page.evaluate(() => {
        const data = window.aladin.view.spectraDisplayer.data;
        return Array.from(data?.values ?? []).filter(Number.isFinite);
    })).toEqual([35, 35, 35, 35]);
    expect(errors).toEqual([]);
});
