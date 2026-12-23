import { test, expect, type Page } from '@playwright/test';
import { openGalacticCube } from './galactic-cube';

// The picture of the view after 300 ms without a frame, without the controls at its border
const idlePicture = async (page: Page) => {
    await page.evaluate(async () => {
        for (let idle = 0; idle < 3; idle = window.aladin.view.animFrameId ? 0 : idle + 1) {
            await new Promise(resolve => setTimeout(resolve, 100));
        }
    });
    return page.screenshot({ clip: { x: 60, y: 60, width: 400, height: 400 } });
};

// An idle view must show the same picture as after one more redraw.
const expectCurrentPicture = async (page: Page) => {
    const idle = await idlePicture(page);
    await page.evaluate(() => window.aladin.view.requestRedraw());
    expect(idle.equals(await idlePicture(page))).toBe(true);
};

// An idle view of 512 x 512 px with local tiles
const open = async (page: Page) => {
    await page.goto('http://localhost:5173/tests/export-animation-loop.html');
    await page.waitForFunction(() => window.aladin?.getBaseImageLayer()?.added);
    // Let the view finish its first resize.
    await idlePicture(page);
    const loaded = page.waitForResponse(response => /Npix\d+\.jpg$/.test(response.url()) && response.ok());
    await page.evaluate(() => {
        window.aladin.setFoV(2);
        window.aladin.gotoRaDec(85.25, -2.45);
    });
    await loaded;
    await idlePicture(page);
};

test('the last frame of a tile fade shows the new tiles only', async ({ page }) => {
    // With 70 ms more between two frames, the last one inside the 200 ms of the fade is well before its end.
    await page.addInitScript(() => {
        const next = window.requestAnimationFrame.bind(window);
        window.requestAnimationFrame = callback => next(() => setTimeout(() => callback(performance.now()), 70));
    });
    await open(page);
    await expectCurrentPicture(page);
});

for (const [name, change] of Object.entries({
    setFoV: aladin => aladin.setFoV(1),
    setFoVRange: aladin => aladin.setFoVRange(0.1, 1),
    reverseLongitude: aladin => aladin.reverseLongitude(true),
    setBackgroundColor: aladin => aladin.setBackgroundColor('red'),
    setOutsideProjectionColor: aladin => aladin.setOutsideProjectionColor('red'),
})) {
    test(name + ' redraws an idle view', async ({ page }) => {
        await open(page);
        if (/Color/.test(name)) {
            // The background and the outside of the projection are visible around a small part of the sky.
            await page.evaluate(() => {
                window.aladin.setFoV(180);
                window.aladin.getBaseImageLayer().setOpacity(0.5);
            });
            await idlePicture(page);
        }
        await page.evaluate(change, await page.evaluateHandle(() => window.aladin));
        await expectCurrentPicture(page);
    });
}

for (const [name, change] of Object.entries({
    setImageSurvey: ({ aladin, survey }) => aladin.setImageSurvey(survey),
    setOverlayImageLayer: ({ aladin, survey }) => aladin.setOverlayImageLayer(survey, 'foreground'),
})) {
    test(name + ' redraws an idle view for a HiPS without a MOC and an Allsky image', async ({ page }) => {
        // The arrival of one of them would ask for a redraw, and so would the choice of a tile format.
        await page.route(/\/(Moc\.fits|Allsky\.jpg)$/, route => route.fulfill({ status: 404 }));
        await open(page);
        await page.evaluate(() => {
            const { aladin } = window;
            // The same sky in other colors
            window.survey = aladin.createImageSurvey('magma', 'magma', aladin.getBaseImageLayer().url, null, null, {
                imgFormat: 'jpeg', colormap: 'magma',
            });
        });
        await page.evaluate(change, await page.evaluateHandle(() => window));
        await page.waitForFunction(() => window.survey.added);
        await expectCurrentPicture(page);
    });
}

for (const [name, change] of Object.entries({
    removeImageLayer: aladin => aladin.removeImageLayer('foreground'),
    swapLayers: aladin => aladin.view.swapLayers(aladin.getStackLayers()[0], 'foreground'),
})) {
    test(name + ' redraws an idle view', async ({ page }) => {
        await open(page);
        await page.evaluate(() => {
            const { aladin } = window;
            // The same sky in other colors
            const foreground = aladin.createImageSurvey('foreground', 'foreground', aladin.getBaseImageLayer().url);
            aladin.setOverlayImageLayer(foreground, 'foreground');
            foreground.setColormap('magma');
        });
        await page.waitForFunction(() => window.aladin.getOverlayImageLayer('foreground')?.added);
        await idlePicture(page);
        await page.evaluate(change, await page.evaluateHandle(() => window.aladin));
        await expectCurrentPicture(page);
    });
}

// A FITS file with two images of the same field, a dark and a bright one
const twoImages = () => Buffer.concat([['SIMPLE  =                    T', 40], ["XTENSION= 'IMAGE   '", 90]].map(([first, value]) => {
    const numbers = {
        BITPIX: -32, NAXIS: 2, NAXIS1: 64, NAXIS2: 64, CRPIX1: 32.5, CRPIX2: 32.5, CRVAL1: 85.25, CRVAL2: -2.45, CDELT1: -0.01, CDELT2: 0.01,
    };
    const cards = [
        first, ...Object.entries(numbers).map(([key, number]) => key.padEnd(8) + '= ' + String(number).padStart(20)),
        "CTYPE1  = 'RA---TAN'", "CTYPE2  = 'DEC--TAN'", 'END',
    ];
    const hdu = Buffer.alloc(2880 * 7);
    hdu.write(cards.map(card => card.padEnd(80)).join('').padEnd(2880), 'ascii');
    for (let i = 0; i < 64 * 64; i++) hdu.writeFloatBE(value as number, 2880 + 4 * i);
    return hdu;
}));

for (const [name, change] of Object.entries({
    showHDU: image => image.showHDU(1),
    hideHDU: image => image.hideHDU(0),
})) {
    test(name + ' redraws an idle view', async ({ page }) => {
        await page.route('**/two-images.fits', route => route.fulfill({ contentType: 'application/fits', body: twoImages() }));
        await open(page);
        await page.evaluate(() => {
            const { aladin } = window;
            window.image = aladin.createImageFITS(location.origin + '/two-images.fits', { minCut: 1, maxCut: 100, colormap: 'grayscale' });
            aladin.setOverlayImageLayer(window.image, 'images');
        });
        await page.waitForFunction(() => window.image.added);
        await idlePicture(page);
        await page.evaluate(change, await page.evaluateHandle(() => window.image));
        await expectCurrentPicture(page);
    });
}

// A catalog and an overlay at the center of the view
for (const [name, change] of Object.entries({
    'source.setColor': ({ source }) => source.setColor('red'),
    'source.setShape': ({ source }) => source.setShape('circle'),
    'source.setSize': ({ source }) => source.setSize(50),
    'source.setImage': ({ source, redSquare }) => source.setImage(redSquare),
    'source.setImage with an image still loading': async ({ source, redSquare }) => {
        const image = new Image();
        source.setImage(image);
        await new Promise(resolve => setTimeout(resolve, 300));
        image.src = redSquare.toDataURL();
        await image.decode();
    },
    'catalog.setShape with an image still loading': async ({ catalog, redSquare }) => {
        const image = new Image();
        catalog.setShape(image);
        await new Promise(resolve => setTimeout(resolve, 300));
        image.src = redSquare.toDataURL();
        await image.decode();
    },
    'overlay.removeAll': ({ overlay }) => overlay.removeAll(),
    'addOverlay with shapes': ({ A, aladin }) => {
        const overlay = A.graphicOverlay({ color: 'cyan', lineWidth: 4 });
        overlay.addFootprints([A.circle(85.25, -2.45, 0.5)]);
        aladin.addOverlay(overlay);
    },
    'addColormap with a name in use': ({ aladin }) => aladin.addColormap('custom', ['red', 'blue']),
})) {
    test(name + ' redraws an idle view', async ({ page }) => {
        await open(page);
        await page.evaluate(async () => {
            const { aladin } = window;
            const { default: A } = await import('../src/js/A.js');
            const catalog = A.catalog({ color: 'yellow', sourceSize: 20 });
            const source = A.source(85.25, -2.45);
            aladin.addCatalog(catalog);
            catalog.addSources([source]);
            const overlay = A.graphicOverlay({ color: 'lime', lineWidth: 4 });
            aladin.addOverlay(overlay);
            overlay.add(A.circle(85.25, -2.45, 0.3));
            aladin.addColormap('custom', ['black', 'white']);
            aladin.getBaseImageLayer().setColormap('custom');
            const redSquare = document.createElement('canvas');
            redSquare.width = redSquare.height = 30;
            const ctx = redSquare.getContext('2d');
            ctx.fillStyle = 'red';
            ctx.fillRect(0, 0, 30, 30);
            Object.assign(window, { A, catalog, source, overlay, redSquare });
        });
        const before = await idlePicture(page);
        await page.evaluate(change, await page.evaluateHandle(() => window));
        await expectCurrentPicture(page);
        // The change is visible.
        expect(before.equals(await idlePicture(page))).toBe(false);
    });
}

test('setFrequency redraws an idle view of a HiPS cube', async ({ page }) => {
    await openGalacticCube(page, [5, 15, 25, 35]);
    await idlePicture(page);
    await page.evaluate(() => {
        const cube = window.aladin.getBaseImageLayer();
        cube.setFrequency({ value: cube.getFrequency() * (1 + 56 * Math.LN10 / 2 ** 21), unit: 'Hz' });
    });
    await expectCurrentPicture(page);
});
