import { test, expect, type Page } from '@playwright/test';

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
