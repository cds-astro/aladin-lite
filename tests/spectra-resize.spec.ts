import { test, expect } from '@playwright/test';

const errors: string[] = [];
test.beforeEach(async ({ page }) => {
    errors.length = 0;
    page.on('pageerror', error => errors.push(error.message));
});
test.afterEach(async () => {
    expect(errors).toEqual([]);
});

async function openCube(page, time = false) {
    await page.route('**/CDS_P_DSS2_color/properties', route => route.fulfill({
        contentType: 'text/plain',
        body: `creator_did = ivo://example.test/lines
obs_title = Spectral test
hips_version = 1.5
dataproduct_type = ${time ? 'time-cube' : 'spectral-cube'}
hips_frame = equatorial
hips_tile_format = fits
hips_order_hierarchy = ${time ? '2_28 1_27 0_26' : '2_6 1_5 0_4'}
hips_order = 2
hips_order_axis2 = ${time ? 28 : 6}
hips_tile_depth = 4
hips_tile_width = 64
hips_pixel_bitpix = -32
hips_pixel_cut = 0 40
${time ? 't_min = 59999\nt_max = 60001' : 'em_min = 0.1\nem_max = 0.5'}
`,
    }));
    await page.route('**/CDS_P_DSS2_color/**/*.fits', route => route.fulfill({ status: 404 }));
    await page.goto('http://localhost:5173/tests/export-animation-loop.html');
    await page.waitForFunction(() => window.aladin?.getBaseImageLayer()?.added);
    await page.waitForLoadState('networkidle');
    // No FITS response will populate the plot. Request an axis explicitly.
    await page.evaluate(isTime => {
        const layer = window.aladin.getBaseImageLayer();
        if (isTime) layer.setTime((98973530 + 0.5) * 2 ** 31, { format: 'us' });
        else layer.setFrequency({ value: 1e9, unit: 'Hz' });
    }, time);
    await page.waitForFunction(() => window.aladin.view.spectraDisplayer?.data?.freqs?.length >= 2);
}

test('resizing a drawn spectrum schedules a repaint', async ({ page }) => {
    await openCube(page);
    await page.locator('#aladin-lite-div').evaluate(div => div.style.width = '390px');
    await page.waitForFunction(() => window.aladin.view.spectraDisplayer.canvas.width === 390);
    await page.evaluate(() => new Promise(requestAnimationFrame));
    expect(await page.evaluate(() => typeof window.aladin.view.spectraDisplayer.requestRedraw)).toBe('function');
});

test('shrinking a time plot leaves no stale hover date', async ({ page }) => {
    await openCube(page, true);
    await page.evaluate(() => {
        const plot = window.aladin.view.spectraDisplayer;
        const rect = plot.canvas.getBoundingClientRect();
        const write = plot.ctxLabels.fillText;
        window.dates = [];
        plot.ctxLabels.fillText = function(text, x, y) {
            if (x === 0 && y === plot.height - 100) window.dates.push(text);
            return write.apply(this, arguments);
        };
        window.hover = x => window.aladin.view.viewDiv.dispatchEvent(new MouseEvent('mousemove', {
            clientX: rect.left + x, clientY: rect.top + plot.height / 2,
        }));
        window.hover(465);
    });
    expect(await page.evaluate(() => window.dates.length)).toBeGreaterThan(0);
    await page.evaluate(() => {
        window.dates.length = 0;
        document.getElementById('aladin-lite-div').style.width = '390px';
    });
    await page.waitForFunction(() => window.aladin.view.spectraDisplayer.canvas.width === 390);
    const pending = await page.evaluate(async () => {
        const view = window.aladin.view;
        view.requestRedraw();
        await new Promise(requestAnimationFrame);
        await new Promise(requestAnimationFrame);
        return view.spectraDisplayer.needsRedraw;
    });
    expect(pending).toBe(false);
    expect(await page.evaluate(() => window.dates.length)).toBe(0);
    await page.evaluate(() => window.hover(200));
    expect(await page.evaluate(() => window.dates.at(-1))).toMatch(/^2023-\d\d-\d\dT/);
});
