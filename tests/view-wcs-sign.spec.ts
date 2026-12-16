import { test, expect, type Page } from '@playwright/test';

async function setup(page: Page, projection: string) {
    const png = await page.evaluate(() => {
        const canvas = document.createElement('canvas');
        canvas.width = canvas.height = 512;
        return canvas.toDataURL().split(',')[1];
    });
    await page.route('http://localhost:5173/survey/**', route => {
        const path = new URL(route.request().url()).pathname;
        if (path.endsWith('/properties')) return route.fulfill({
            contentType: 'text/plain',
            body: [
                'creator_did = ivo://example.test/anchor', 'obs_title = Anchor',
                'hips_version = 1.4', 'hips_order = 3', 'hips_order_min = 0',
                'hips_tile_width = 512', 'hips_tile_format = png',
                'hips_frame = equatorial', 'dataproduct_type = image', ''
            ].join('\n')
        });
        if (path.includes('/Npix') && path.endsWith('.png')) return route.fulfill({
            contentType: 'image/png', body: Buffer.from(png, 'base64')
        });
        return route.fulfill({ status: 404 });
    });
    await page.goto('http://localhost:5173/tests/view-wcs-sign.html?' + projection);
    await page.waitForFunction(() => window.aladin?.getBaseImageLayer()?.added);
    await page.waitForLoadState('networkidle');
}

for (const projection of ['TAN', 'SIN']) {
    test(projection + ' WCS follows the camera after a longitude flip', async ({ page }) => {
        await setup(page, projection);
        for (const reversed of [false, true, false]) {
            const values = await page.evaluate(reversed => {
                const a = window.aladin;
                a.reverseLongitude(reversed);
                const wcs = a.getViewWCS();
                const east = a.world2pix(42.4, 19, 'icrs');
                const right = a.pix2world(352, 256, 'icrs');
                return [east[0] - 256, right[0] - 42, wcs.CDELT1].map(Math.sign);
            }, reversed);
            const sign = reversed ? 1 : -1;
            expect(values).toEqual([sign, sign, sign]);
        }
    });

    test(projection + ' PNG uses one reflection for a rotated view', async ({ page }) => {
        await setup(page, projection);
        for (const reversed of [false, true]) {
            const data = await page.evaluate(async reversed => {
                const a = window.aladin;
                a.reverseLongitude(reversed);
                a.setRotation(27);
                const wcs = a.getViewWCS();
                const text = new TextDecoder().decode(await a.getViewArrayBuffer(false));
                const scale = text.match(/<avm:Spatial.Scale>\s*<rdf:Seq>\s*<rdf:li>([^<]+)/);
                const rotation = text.match(/<avm:Spatial.Rotation>([^<]+)/);
                return { wcs, scale: Number(scale?.[1]), rotation: Number(rotation?.[1]) };
            }, reversed);
            expect(data.wcs.LONPOLE).toBeCloseTo(153, 7);
            expect(data.rotation).toBeCloseTo(27, 7);
            expect(data.scale).toBeCloseTo(data.wcs.CDELT1, 10);
            expect(Math.sign(data.scale)).toBe(reversed ? 1 : -1);
        }
    });
}

test('removing the only image leaves celestial WCS and PNG export available', async ({ page }) => {
    await setup(page, 'TAN');
    const result = await page.evaluate(async () => {
        const a = window.aladin;
        a.removeImageLayer(a.getStackLayers()[0]);
        a.reverseLongitude(true);
        const wcs = a.getViewWCS();
        const png = await a.getViewArrayBuffer(false);
        return [a.getStackLayers().length, wcs.CTYPE1, Math.sign(wcs.CDELT1),
            new TextDecoder().decode(png).includes('avm:Spatial.ReferenceValue')];
    });
    expect(result).toEqual([0, 'RA---TAN', 1, true]);
});
