import { test, expect } from '@playwright/test';

for (const projection of ['TAN', 'SIN']) {
    test(projection + ' WCS and PNG use the projected pixel scale', async ({ page }) => {
        const png = await page.evaluate(() => {
            const canvas = document.createElement('canvas');
            canvas.width = canvas.height = 512;
            return canvas.toDataURL().split(',')[1];
        });
        await page.route('http://localhost:5173/plane/**', route =>
            route.request().url().includes('/Npix')
                ? route.fulfill({ contentType: 'image/png', body: Buffer.from(png, 'base64') })
                : route.fulfill({ status: 404 })
        );
        await page.goto('http://localhost:5173/tests/view-wcs-scale.html?' + projection);
        await page.waitForFunction(() => window.aladin?.getBaseImageLayer()?.added);
        await page.waitForLoadState('networkidle');
        for (const fov of [2, 20, 45, projection === 'TAN' ? 150 : 240]) {
            const data = await page.evaluate(async fov => {
                const a = window.aladin;
                a.setFoV(fov);
                a.setRotation(27);
                const [w, h] = a.getSize();
                const wcs = a.getViewWCS();
                const sky = a.pix2world(w / 2 + 128, h / 2 + 96, 'icrs');
                const text = new TextDecoder().decode(await a.getViewArrayBuffer(false));
                const seq = text.match(/<avm:Spatial.Scale>([\s\S]*?)<\/avm:Spatial.Scale>/);
                const scale = [...(seq?.[1] || '').matchAll(/<rdf:li>([^<]+)<\/rdf:li>/g)]
                    .map(m => Number(m[1]));
                return { wcs, sky: [...sky], scale };
            }, fov);
            const { wcs, sky, scale } = data;
            expect(wcs.CTYPE1).toBe('RA---' + projection);
            expect(scale).toEqual([wcs.CDELT1, wcs.CDELT2]);
            // Compare the true angular separation to the projected radius
            // at a point 160 pixels from the field center.
            const rad = Math.PI / 180;
            const delta = Math.acos(
                Math.sin(wcs.CRVAL2 * rad) * Math.sin(sky[1] * rad) +
                Math.cos(wcs.CRVAL2 * rad) * Math.cos(sky[1] * rad) *
                Math.cos((sky[0] - wcs.CRVAL1) * rad)
            );
            const radius = (projection === 'TAN' ? Math.tan(delta) : Math.sin(delta)) / rad;
            expect.soft(radius / -wcs.CDELT1).toBeCloseTo(160, 4);
            expect.soft(radius / wcs.CDELT2).toBeCloseTo(160, 4);
        }
    });
}
