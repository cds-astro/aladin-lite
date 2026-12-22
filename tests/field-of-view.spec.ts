import { test, expect } from '@playwright/test';

for (const width of [512, 1280]) {
    test('the view opens with the fov option in a window of ' + width + ' px', async ({ page }) => {
        await page.setViewportSize({ width, height: 720 });
        // A view of 512 x 512 px with fov: 2
        await page.goto('http://localhost:5173/tests/export-animation-loop.html');
        await page.waitForFunction(() => window.aladin?.getBaseImageLayer()?.added);
        const { fov, sky } = await page.evaluate(() => ({
            fov: window.aladin.getFoV(),
            sky: [0, 512].map(y => window.aladin.pix2world(256, y, 'icrs')[1]),
        }));
        expect(fov[0]).toBeCloseTo(2, 4);
        expect(fov[1]).toBeCloseTo(2, 4);
        expect(Math.abs(sky[0] - sky[1])).toBeCloseTo(2, 2);
    });
}

test('a view that starts in full screen opens with the fov option', async ({ page }) => {
    await page.goto('http://localhost:5173/tests/export-animation-loop.html');
    await page.waitForFunction(() => window.aladin);
    const { fov, size } = await page.evaluate(async () => {
        const { default: A } = await import('/src/js/A.js' as string);
        const div = document.createElement('div');
        div.style.cssText = 'width: 300px; height: 300px';
        document.body.append(div);
        const aladin = A.aladin(div, { survey: 'none', fov: 5, fullScreen: true, log: false });
        await new Promise(resolve => setTimeout(resolve, 300));
        return { fov: aladin.getFoV()[0], size: aladin.getSize() };
    });
    expect(size).toEqual([page.viewportSize()!.width, page.viewportSize()!.height]);
    expect(fov).toBeCloseTo(5, 4);
});
