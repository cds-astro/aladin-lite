import { test, expect } from '@playwright/test';

const card = (key: string, value: string) => (key.padEnd(8) + '= ' + value.padStart(20)).padEnd(80);

// A 64 x 64 FITS tile of one value.
const tile = (value: number) => {
    const header = [
        card('SIMPLE', 'T'), card('BITPIX', '-32'), card('NAXIS', '2'),
        card('NAXIS1', '64'), card('NAXIS2', '64'), 'END'.padEnd(80),
    ].join('').padEnd(2880);
    const data = Buffer.alloc(Math.ceil(64 * 64 * 4 / 2880) * 2880);
    for (let i = 0; i < 64 * 64; i++) data.writeFloatBE(value, 4 * i);
    return Buffer.concat([Buffer.from(header, 'ascii'), data]);
};

const properties = `creator_did = ivo://test/P/edge
obs_title = Tile numbers
dataproduct_type = image
hips_version = 1.4
hips_tile_format = fits
hips_order = 3
hips_order_min = 0
hips_tile_width = 64
hips_pixel_bitpix = -32
hips_frame = galactic
`;

test('HiPS.readPixel reads the points where FITS tiles meet', async ({ page }) => {
    // Every pixel of a tile holds the HEALPix number of the tile.
    await page.route('http://localhost:5173/edge/**', route => {
        const url = route.request().url();
        const pix = url.match(/Npix(\d+)\.fits/);
        if (pix) return route.fulfill({ contentType: 'image/fits', body: tile(Number(pix[1])) });
        return route.fulfill(url.endsWith('/properties')
            ? { contentType: 'text/plain', body: properties }
            : { status: 404 });
    });
    await page.goto('http://localhost:5173/tests/readpixel-tile-edge.html');
    await page.waitForFunction(() => window.aladin?.getBaseImageLayer()?.added);
    // The first point is on the last row of its tile, the second one on the last column.
    for (const point of [[0, 0], [180, 41.810314895778596]]) {
        await page.evaluate(([lon, lat]) => window.aladin.gotoPosition(lon, lat, 'galactic'), point);
        // Wait until the tiles around the center of the view are drawn.
        const values = await page.waitForFunction(() => {
            const { aladin } = window;
            aladin.view.requestRedraw();
            const read = ([x, y]) => aladin.getBaseImageLayer().readPixel(x, y);
            const around = [[256, 200], [256, 312], [200, 256], [312, 256]].map(read);
            return around.every(value => typeof value === 'number') && { around, center: read([256, 256]) };
        });
        const { around, center } = await values.jsonValue();
        expect(around).toContain(center);
    }
});
