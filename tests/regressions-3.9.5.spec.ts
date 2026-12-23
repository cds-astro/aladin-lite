import { test, expect, type Page } from '@playwright/test';

// A 512 x 512 px view without any survey
const open = async (page: Page) => {
    await page.goto('http://localhost:5173/tests/zoom-factor.html');
    await page.waitForFunction(() => window.aladin?.getZoomFactor() > 0);
    await page.waitForLoadState('networkidle');
};

// A HiPS made of a single tile picture. Returns the names of the tiles requested.
const serveHiPS = async (page: Page, properties: string, tile?: Buffer) => {
    const tiles: string[] = [];
    await page.route('**/hips-test/**', route => {
        const url = route.request().url();
        if (url.includes('properties')) {
            return route.fulfill({
                contentType: 'text/plain',
                body: `creator_did = ivo://example.test/hips
obs_title = test
hips_version = 1.4
hips_frame = equatorial
hips_tile_format = png
hips_order = 3
hips_order_min = 0
hips_tile_width = 512
${properties}
`,
            });
        }
        if (url.includes('Npix')) tiles.push(url.replace(/.*\//, ''));
        return tile ? route.fulfill({ contentType: 'image/png', body: tile }) : route.fulfill({ status: 404 });
    });
    return tiles;
};

test('positionChanged tells whether the user is dragging', async ({ page }) => {
    await open(page);
    // The value of dragging of all the events sent by an action
    const events = async (action: () => Promise<unknown>) => {
        await page.evaluate(() => {
            window.events = [];
            window.aladin.on('positionChanged', ({ dragging }) => window.events.push(dragging));
        });
        await action();
        await page.waitForTimeout(500);
        return page.evaluate(() => window.events);
    };

    expect(await events(() => page.evaluate(() => window.aladin.gotoRaDec(10, 20)))).toEqual([false]);
    expect(await events(() => page.evaluate(() => window.aladin.setFoV(5)))).toEqual([]);
    expect(await events(() => page.evaluate(() => window.aladin.setRotation(30)))).toEqual([]);

    const drag = await events(async () => {
        await page.mouse.move(200, 200);
        await page.mouse.down();
        await page.mouse.move(300, 250, { steps: 10 });
        await page.waitForTimeout(200);
        await page.mouse.up();
    });
    expect(drag[0]).toBe(true);
    expect(drag.at(-1)).toBe(false);
});

for (const scaled of ['body', '#sky']) {
    test(`the mouse position is right when ${scaled} is scaled`, async ({ page }) => {
        await open(page);
        await page.evaluate(scaled => {
            const { style } = document.querySelector(scaled);
            style.transformOrigin = '0 0';
            style.transform = 'scale(0.5)';
            window.aladin.on('click', ({ x, y }) => window.clicked = [x, y]);
        }, scaled);
        await page.mouse.click(150, 100);
        expect(await page.evaluate(() => window.clicked)).toEqual([300, 200]);
    });
}

test('each slice of a HiPS cube shows its own frame', async ({ page }) => {
    await open(page);
    const tiles = await serveHiPS(page, `dataproduct_type = cube
hips_cube_depth = 5
hips_cube_firstframe = 2
em_min = 4e-7
em_max = 8e-7`);
    await page.evaluate(() => {
        window.cube = window.aladin.newImageSurvey(location.origin + '/hips-test');
        window.aladin.setBaseImageLayer(window.cube);
    });
    await page.waitForFunction(() => window.cube.added);
    for (const slice of [0, 1, 2, 3, 4]) {
        // Another field, so that the tiles are always new ones
        await page.waitForTimeout(500);
        tiles.length = 0;
        await page.evaluate(slice => {
            window.cube.setSliceNumber(slice);
            window.aladin.gotoRaDec(60 * slice, 0);
        }, slice);
        await page.waitForTimeout(700);
        const frames = tiles.map(name => +(name.match(/_(\d+)\.png/)?.[1] ?? 0));
        expect([...new Set(frames)]).toEqual([slice]);
    }
});

test('the vertices of a polygon selection are the points clicked', async ({ page }) => {
    await open(page);
    const points = [[100, 100], [400, 110], [420, 400], [110, 390]];
    await page.evaluate(() => window.aladin.select('poly', selection => window.selection = selection));
    for (const [x, y] of points) {
        await page.mouse.move(x, y, { steps: 3 });
        // Frames are drawn while the button is down
        await page.mouse.click(x, y, { delay: 100 });
    }
    await page.mouse.move(112, 112, { steps: 3 });
    await page.mouse.click(112, 112, { delay: 100 });
    await page.waitForFunction(() => window.selection);
    expect(await page.evaluate(() => window.selection.vertices.map(({ x, y }) => [x, y]))).toEqual(points);
});

for (const colormap of ['magma', 'native']) {
    test(`the web page is not visible through a full sky PNG HiPS (${colormap})`, async ({ page }) => {
        await open(page);
        // Left half gray, right half transparent
        const tile = await page.evaluate(() => {
            const canvas = document.createElement('canvas');
            canvas.width = canvas.height = 512;
            const ctx = canvas.getContext('2d');
            ctx.fillStyle = 'gray';
            ctx.fillRect(0, 0, 256, 512);
            return canvas.toDataURL('image/png').split(',')[1];
        });
        const tiles = await serveHiPS(page, 'dataproduct_type = image\nmoc_sky_fraction = 1', Buffer.from(tile, 'base64'));
        await page.evaluate(colormap => {
            window.aladin.setFoV(20);
            window.aladin.setBaseImageLayer(window.aladin.newImageSurvey(location.origin + '/hips-test', { colormap }));
        }, colormap);
        await expect.poll(() => tiles.length).toBeGreaterThan(0);
        await page.waitForTimeout(1000);
        const [minAlpha, colors] = await page.evaluate(() => {
            const v = window.aladin.view;
            v.needRedraw = true;
            v.redrawFrame();
            const canvas = v.wasm.canvas();
            const gl = canvas.getContext('webgl2');
            const rgba = new Uint8Array(4 * canvas.width * canvas.height);
            gl.readPixels(0, 0, canvas.width, canvas.height, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
            return [
                rgba.reduce((min, value, i) => i % 4 === 3 ? Math.min(min, value) : min, 255),
                new Set(rgba.filter((_, i) => i % 4 === 0)).size,
            ];
        });
        expect(colors).toBeGreaterThan(1);
        expect(minAlpha).toBe(255);
    });
}

test('setTime reads MJD by default, and JD', async ({ page }) => {
    await open(page);
    const times = await page.evaluate(() => {
        const hips = window.aladin.newImageSurvey(location.origin + '/hips-test');
        const times = [];
        hips.view = { wasm: { setQty: (_, us) => times.push(us) }, requestRedraw() {} };
        hips.setTime(52640);
        hips.setTime(52640, { format: 'mjd' });
        hips.setTime(2452640.5, { format: 'jd' });
        return times;
    });
    expect(times).toEqual(Array(3).fill(2452640.5 * 86400e6));
});
