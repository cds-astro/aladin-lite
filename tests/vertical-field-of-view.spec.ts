import { test, expect } from '@playwright/test';

test.beforeEach(async ({ page }) => {
    // A view of 512 x 512 px
    await page.goto('http://localhost:5173/tests/export-animation-loop.html');
    await page.waitForFunction(() => window.aladin?.getBaseImageLayer()?.added);
});

const setHeight = (height: number) => new Promise<void>(resolve => {
    const div = document.getElementById('aladin-lite-div')!;
    // The camera takes a new size a little after the layout and then reports its zoom.
    const zoomed = () => {
        if (window.aladin.getSize()[1] !== height) return;
        div.removeEventListener('AL:zoom.changed', zoomed);
        resolve();
    };
    div.addEventListener('AL:zoom.changed', zoomed);
    div.style.height = height + 'px';
});

test('the vertical field of view follows a view that gets taller', async ({ page }) => {
    await page.evaluate(setHeight, 256);
    await page.evaluate(() => window.aladin.setFoV(2));
    for (const height of [384, 512, 640]) {
        await page.evaluate(setHeight, height);
        const [x, y] = await page.evaluate(() => window.aladin.getFoV());
        expect(x).toBeCloseTo(2, 4);
        expect(y).toBeCloseTo(2 * height / 512, 4);
    }
});

test('the vertical field of view follows a zoom from the whole sky', async ({ page }) => {
    // The sphere does not fill the height of this view.
    await page.evaluate(setHeight, 640);
    const fov = await page.evaluate(() => {
        window.aladin.setProjection('SIN');
        window.aladin.setFoV(180);
        const all = window.aladin.getFoV();
        window.aladin.setFoV(2);
        return { all, zoomed: window.aladin.getFoV() };
    });
    expect(fov.all[1]).toBeCloseTo(180, 4);
    expect(fov.zoomed[0]).toBeCloseTo(2, 4);
    expect(fov.zoomed[1]).toBeCloseTo(2.5, 4);
});
