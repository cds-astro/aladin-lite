import { test, expect } from '@playwright/test';

// An export or readCanvas while the view glides after a fling (inertia) must
// not break the view
test('export during inertia', async ({ page }) => {
    await page.goto('http://localhost:5173/tests/export-during-inertia.html');
    await page.waitForFunction(() => window.aladin !== undefined);
    await page.waitForLoadState('networkidle');

    const result = await page.evaluate(async () => {
        const aladin = window.aladin;
        const canvas = aladin.view.catalogCanvas;
        const rect = canvas.getBoundingClientRect();
        const nextFrame = () => new Promise((resolve) => requestAnimationFrame(resolve));
        const mouse = (type, x) => canvas.dispatchEvent(new MouseEvent(type, {
            bubbles: true,
            clientX: rect.left + x,
            clientY: rect.top + 256,
        }));

        // Fling the view: 8 moves of 25 px, one per frame, then release
        let x = 156;
        mouse('mousedown', x);
        for (let i = 0; i < 8; i++) {
            await nextFrame();
            x += 25;
            mouse('mousemove', x);
        }
        mouse('mouseup', x);
        await nextFrame();

        // The view still moves after the release: it glides
        const c1 = Array.from(aladin.getRaDec());
        await nextFrame();
        const c2 = Array.from(aladin.getRaDec());
        const inertia = c1[0] !== c2[0] || c1[1] !== c2[1];
        let error = null;
        try {
            await aladin.getViewDataURL();
            aladin.readCanvas();
        } catch (e) {
            error = String(e);
        }

        await new Promise((resolve) => setTimeout(resolve, 3000));
        let center;
        try {
            center = Array.from(aladin.getRaDec());
        } catch (e) {
            center = String(e);
        }
        return { inertia, error, center };
    });

    expect(result.inertia).toBe(true);
    expect(result.error).toBeNull();
    expect(Array.isArray(result.center) && result.center.every(Number.isFinite)).toBe(true);
});
