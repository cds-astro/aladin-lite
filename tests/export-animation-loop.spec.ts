import { test, expect } from '@playwright/test';

// Exports and canvas reads redraw the view, but must not start another
// requestAnimationFrame loop each time
test('exports do not start extra animation loops', async ({ page }) => {
    await page.addInitScript(() => {
        const requestAnimationFrame = window.requestAnimationFrame;
        window.animationFrameRequests = 0;
        window.requestAnimationFrame = (callback) => {
            window.animationFrameRequests++;
            return requestAnimationFrame.call(window, callback);
        };
    });
    await page.goto('http://localhost:5173/tests/export-animation-loop.html');
    await page.waitForFunction(() => window.aladin !== undefined);
    await page.waitForLoadState('networkidle');

    const requestsPerSecond = () => page.evaluate(async () => {
        const start = window.animationFrameRequests;
        await new Promise((resolve) => setTimeout(resolve, 1000));
        return window.animationFrameRequests - start;
    });

    const before = await requestsPerSecond();
    await page.evaluate(async () => {
        for (let i = 0; i < 10; i++) {
            await window.aladin.getViewDataURL();
            window.aladin.readCanvas();
        }
    });
    const after = await requestsPerSecond();

    expect(before).toBeGreaterThan(0);
    expect(after).toBeLessThan(1.5 * before);
});
