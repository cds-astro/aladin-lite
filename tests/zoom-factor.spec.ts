import { test, expect } from '@playwright/test';

test.beforeEach(async ({ page }) => {
    await page.goto('http://localhost:5173/tests/zoom-factor.html');
    await page.waitForFunction(() => window.aladin?.getZoomFactor() > 0);
    await page.waitForLoadState('networkidle');
});

test('setZoomFactor updates a settled camera and the next overlay draw', async ({ page }) => {
    const result = await page.evaluate(async () => {
        const a = window.aladin;
        const before = a.getZoomFactor();
        const marker = a.pix2world(320, 256);
        const { default: A } = await import("../src/js/A.js");
        const catalog = A.catalog({name: 'Targets'});
        a.addCatalog(catalog);
        const source = A.source(...marker);
        catalog.addSources([source]);
        const frame = () => new Promise(requestAnimationFrame);
        await frame();
        await frame();
        const from = source.x;
        a.setZoomFactor(before / 2);
        const immediate = a.getZoomFactor();
        await frame();
        await frame();
        return { ratio: immediate / before, from, to: source.x };
    });
    expect(result.ratio).toBeCloseTo(0.5, 6);
    expect(result.from).toBeCloseTo(320, 2);
    expect(result.to).toBeCloseTo(384, 2);
});

test('custom wheel handler applies the resolved camera zoom', async ({ page }) => {
    const result = await page.evaluate(() => {
        const a = window.aladin;
        const before = a.getZoomFactor();
        a.on('wheelTriggered', () => a.setZoomFactor(a.getZoomFactor() / 1.2));
        const canvas = a.view.catalogCanvas;
        canvas.dispatchEvent(new WheelEvent('wheel', { bubbles: true, deltaY: -10 }));
        return a.getZoomFactor() / before;
    });
    expect(result).toBeCloseTo(1 / 1.2, 6);
});

test('two-touch zoom persists after release', async ({ page }) => {
    const ratio = await page.evaluate(async () => {
        const a = window.aladin;
        const canvas = a.view.catalogCanvas;
        const before = a.getZoomFactor();
        const send = (type, radius) => {
            const changedTouches = [256 - radius, 256 + radius].map(clientX => ({ clientX, clientY: 256 }));
            const touches = type === 'touchend' ? [] : changedTouches;
            const event = new Event(type, { bubbles: true, cancelable: true });
            canvas.dispatchEvent(Object.assign(event, { touches, targetTouches: touches, changedTouches }));
        };
        send('touchstart', 50);
        send('touchmove', 100);
        send('touchend', 100);
        await new Promise(requestAnimationFrame);
        await new Promise(requestAnimationFrame);
        return a.getZoomFactor() / before;
    });
    expect(ratio).toBeCloseTo(0.5, 6);
});
