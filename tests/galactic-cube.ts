import type { Page } from '@playwright/test';

// With a Galactic HEALPix grid, Astropy places the ICRS target in order-2
// tile 151 (l=155.378059, b=-28.087690). The same numbers in ICRS give tile 3.
export async function openGalacticCube(page: Page, channels = [35, 35, 35, 35]) {
    const url = 'http://localhost:5173/tests/galactic-cube.html';
    const hz = (bin: number) => 10 ** (-18 + 56 * bin / 2 ** 21);
    const selected = hz(1016834.5);
    const first = hz(1016832.5);
    const header = Object.entries({
        SIMPLE: 'T', BITPIX: -32, NAXIS: 3, NAXIS1: 64, NAXIS2: 64, NAXIS3: 4,
        CTYPE3: "'FREQ-LOG'", CUNIT3: "'Hz'", CRPIX3: 1, CRVAL3: first,
        CDELT3: first * 56 * Math.LN10 / 2 ** 21,
    }).map(([key, value]) => {
        const val = String(value).toUpperCase();
        return (key.padEnd(8) + '= ' + (val.startsWith("'") ? val : val.padStart(20))).padEnd(80);
    }).join('');
    const tile = Buffer.alloc(2880 * (1 + Math.ceil(64 * 64 * 4 * 4 / 2880)));
    tile.write((header + 'END').padEnd(2880), 'ascii');
    for (let i = 0; i < 64 * 64 * 4; i++) tile.writeFloatBE(channels[Math.floor(i / 4096)], 2880 + 4 * i);

    await page.route(url, route => route.fulfill({
        contentType: 'text/html',
        body: `<!doctype html><div id="field" style="width:640px;height:480px"></div>
            <script type="module">
                import A from '../src/js/A.js';
                await A.init;
                window.aladin = A.aladin('#field', {
                    target: '44.82421875 26.610097810733922', cooFrame: 'ICRS',
                    fov: 0.6, survey: [],
                    hipsList: [], log: false, samp: false, showReticle: false,
                });
            </script>`,
    }));
    await page.route('**/cube/**/*.fits', route => {
        if (route.request().url().endsWith('/Norder2_18/Dir0_254200/Npix151_254208.fits')) {
            return route.fulfill({ contentType: 'application/fits', body: tile });
        }
        return route.fulfill({ status: 404 });
    });
    await page.route('**/cube/properties', route => route.fulfill({
        contentType: 'text/plain',
        body: `creator_did = ivo://example.test/galactic
obs_title = Galactic markers
hips_version = 1.5
dataproduct_type = spectral-cube
hips_frame = galactic
hips_tile_format = fits
hips_order_hierarchy = 2_18 1_17 0_16
hips_order = 2
hips_order_axis2 = 18
hips_tile_depth = 4
hips_tile_width = 64
hips_pixel_bitpix = -32
hips_pixel_cut = 0 40
hips_initial_freq = ${selected}
obs_restfreq = 1150000000
em_min = ${299792458 / hz(1016836)}
em_max = ${299792458 / hz(1016832)}
`,
    }));
    const response = page.waitForResponse(r => r.url().endsWith('/Npix151_254208.fits') && r.ok());
    await page.goto(url);
    // Let the viewer finish its initial layout before attaching the cube.
    await page.waitForFunction(() => window.aladin !== undefined);
    await page.waitForLoadState('networkidle');
    await page.evaluate(() => { window.aladin.setBaseImageLayer(location.origin + '/cube'); });
    await page.waitForFunction(() => window.aladin?.getBaseImageLayer()?.added);
    await page.evaluate(hz => {
        const a = window.aladin;
        a.getBaseImageLayer().setFrequency({ value: hz, unit: 'Hz' });
        a.view.requestRedraw();
    }, selected);
    await response;
}
