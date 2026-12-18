import { test, expect } from '@playwright/test';

test.beforeEach(async ({ page }) => {
    // Serve a known colour at every tile depth of the local example.
    const jpeg = await page.evaluate(() => {
        const canvas = document.createElement('canvas');
        canvas.width = canvas.height = 512;
        const ctx = canvas.getContext('2d')!;
        ctx.fillStyle = 'red';
        ctx.fillRect(0, 0, 512, 512);
        return canvas.toDataURL('image/jpeg').split(',')[1];
    });
    await page.route('**/Npix*.jpg', route => route.fulfill({
        contentType: 'image/jpeg', body: Buffer.from(jpeg, 'base64'),
    }));
    await page.addInitScript(() => {
        const requestAnimationFrame = window.requestAnimationFrame;
        window.animationFrameRequests = 0;
        window.requestAnimationFrame = (callback) => {
            if (callback === window.aladin?.view.redrawClbk) window.animationFrameRequests++;
            return requestAnimationFrame.call(window, callback);
        };
    });
    await page.goto('http://localhost:5173/tests/export-animation-loop.html');
    await page.waitForFunction(() => window.aladin?.getBaseImageLayer()?.added);
    await page.waitForLoadState('networkidle');
    await page.waitForFunction(() => window.aladin.view.animFrameId === null);
});

test('idle exports and canvas reads capture the sky without restarting the loop', async ({ page }) => {
    const { pixels, requests } = await page.evaluate(async () => {
        const start = window.animationFrameRequests;
        const ctx = document.createElement('canvas').getContext('2d')!;
        const pixels = [];
        for (let i = 0; i < 2; i++) {
            const img = new Image();
            img.src = await window.aladin.getViewDataURL({ logo: false });
            await img.decode();
            // Sample away from the reticle, after the drawing buffer is discarded.
            ctx.drawImage(img, 128, 128, 1, 1, 0, 0, 1, 1);
            pixels.push([...ctx.getImageData(0, 0, 1, 1).data]);
            pixels.push([...window.aladin.readCanvas({ x: 128, y: 128 }).data]);
        }
        return { pixels, requests: window.animationFrameRequests - start };
    });
    expect(requests).toBe(0);
    // Allow a few levels for JPEG compression.
    for (const [r, g, b, a] of pixels) {
        expect(a).toBe(255);
        expect(r).toBeGreaterThan(250);
        expect(Math.max(g, b)).toBeLessThan(5);
    }
});

test('a canvas read preserves the queued frame', async ({ page }) => {
    const requests = await page.evaluate(() => {
        const start = window.animationFrameRequests;
        const { view } = window.aladin;
        view.requestRedraw();
        window.aladin.readCanvas();
        view.requestRedraw();
        return window.animationFrameRequests - start;
    });
    expect(requests).toBe(1);
});

test('a tile lookup deferred by the throttle keeps the viewer active until it runs', async ({ page }) => {
    const pending = await page.evaluate(() => {
        const { aladin } = window;
        const { view } = aladin;
        // An empty layer stack isolates scheduling from network transfers and tile uploads.
        aladin.removeImageLayer(view.getFirstLayer());
        const now = performance.now.bind(performance);
        let time = now() + 250;
        const saved = Object.getOwnPropertyDescriptor(performance, 'now');
        Object.defineProperty(performance, 'now', { configurable: true, value: () => time });
        try {
            // Complete one lookup and then move again before the throttle allows another.
            view.wasm.setFieldOfView(5);
            const first = view.wasm.poll(0).has_pending;
            view.wasm.setFieldOfView(10);
            const deferred = view.wasm.poll(0).has_pending;
            time += 250;
            const finished = view.wasm.poll(0).has_pending;
            return { first, deferred, finished };
        } finally {
            if (saved) Object.defineProperty(performance, 'now', saved);
            else Reflect.deleteProperty(performance, 'now');
        }
    });
    expect(pending).toEqual({ first: false, deferred: true, finished: false });
});
