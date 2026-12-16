import { test, expect } from '@playwright/test';

// Order 8 in frequency, four channels per FITS tile. Channel 248 is
// the first plane in tile 62. Give each plane a distinct intensity.
const hz = (cell: number) => 10 ** (-18 + 56 * cell / 512);
const rest = 1.15e9;
const c = 299792458;
const tile = Buffer.alloc(2880 * (1 + Math.ceil(64 * 64 * 4 * 4 / 2880)));
const cards = Object.entries({
    SIMPLE: 'T', BITPIX: -32, NAXIS: 3, NAXIS1: 64, NAXIS2: 64, NAXIS3: 4,
    CTYPE3: "'FREQ-LOG'", CUNIT3: "'Hz'", CRPIX3: 1, CRVAL3: hz(248.5),
    CDELT3: hz(248.5) * 56 * Math.LN10 / 512,
}).map(([key, value]) => {
    const field = String(value).toUpperCase();
    return (key.padEnd(8) + '= ' + (field.startsWith("'") ? field : field.padStart(20))).padEnd(80);
});
tile.write((cards.join('') + 'END').padEnd(2880), 'ascii');
for (let i = 0; i < 64 * 64 * 4; i++) tile.writeFloatBE(11 + Math.floor(i / 4096), 2880 + 4 * i);

test.beforeEach(async ({ page }) => {
    await page.route('**/spectrum/properties', route => route.fulfill({
        contentType: 'text/plain',
        body: `creator_did = ivo://example.test/lines
obs_title = Spectral test
hips_version = 1.5
dataproduct_type = spectral-cube
hips_frame = equatorial
hips_tile_format = fits
hips_order_hierarchy = 2_6 1_5 0_4
hips_order = 2
hips_order_axis2 = 6
hips_tile_depth = 4
hips_tile_width = 64
hips_pixel_bitpix = -32
hips_pixel_cut = 0 40
hips_initial_freq = ${hz(248.5)}
obs_restfreq = ${rest}
em_min = ${c / hz(252)}
em_max = ${c / hz(248)}
`,
    }));
    await page.route('**/spectrum/**/*.fits', route =>
        route.request().url().endsWith('/Norder2_6/Dir0_60/Npix3_62.fits')
            ? route.fulfill({ contentType: 'application/fits', body: tile })
            : route.fulfill({ status: 404 })
    );
    const errors: string[] = [];
    page.on('pageerror', error => errors.push(error.message));
    const url = 'http://localhost:5173/tests/spectral-labels.html';
    await page.route(url, route => route.fulfill({
        contentType: 'text/html',
        body: `<!doctype html><div id="field" style="width:640px;height:480px"></div>
            <script type="module">
                import A from '../src/js/A.js';
                await A.init;
                window.aladin = A.aladin('#field', {
                    target: '44.82421875 26.61009781', fov: 1, survey: [],
                    hipsList: [], log: false, samp: false,
                });
            </script>`,
    }));
    await page.goto(url);
    // Let the viewer finish its initial layout before attaching the cube.
    await page.waitForFunction(() => window.aladin !== undefined);
    await page.waitForLoadState('networkidle');
    await page.evaluate(() => { window.aladin.setBaseImageLayer(location.origin + '/spectrum'); });
    await page.waitForFunction(() => window.aladin?.getBaseImageLayer()?.added);
    await page.waitForLoadState('networkidle');
    await page.evaluate(value => {
        const a = window.aladin;
        a.getBaseImageLayer().setFrequency({ value, unit: 'Hz' });
        a.view.requestRedraw();
    }, hz(248.5));
    await page.waitForFunction(() => window.aladin.view.spectraDisplayer.data?.values.includes(11));
    expect(errors).toEqual([]);
});

test('cropping a partial tile keeps each coordinate with its intensity', async ({ page }) => {
    const data = await page.evaluate(() => {
        const { freqs, values } = window.aladin.view.spectraDisplayer.data;
        return { count: values.length, labels: freqs.length, frequency: freqs[values.indexOf(11)] };
    });
    expect(data.labels).toBe(data.count);
    expect(data.frequency).toBe(Math.fround(hz(248)));
});

test('hover on a reversed axis still labels channel 248', async ({ page }) => {
    for (const [unit, expected, suffix] of [
        ['λ', c / hz(248) * 1000, 'mm'],
        ['v', c * (1 - hz(248) / rest) / 1000, 'km/s'],
    ] as const) {
        await page.locator('.aladin-spectra-unit select,select.aladin-spectra-unit').first().selectOption(unit);
        const label = await page.evaluate(() => {
            const plot = window.aladin.view.spectraDisplayer;
            plot.lastMouse = { x: plot.data.values.indexOf(11) * plot.scaleX, y: 0 };
            const write = plot.ctxLabels.fillText;
            let hover = '';
            plot.ctxLabels.fillText = function(text, x, y) {
                if (x === 0 && y === plot.height - 100) hover = text;
                return write.apply(this, arguments);
            };
            plot._redraw();
            plot.ctxLabels.fillText = write;
            return hover;
        });
        const [value, units] = label.split(' ');
        expect(units).toBe(suffix);
        expect(Number(value) / expected).toBeCloseTo(1, 5);
    }
});
