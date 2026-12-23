import { test, expect, type Page } from '@playwright/test';

test.beforeEach(async ({ page }) => {
    await page.goto('http://localhost:5173/tests/zoom-factor.html');
    await page.waitForFunction(() => window.aladin?.getZoomFactor() > 0);
    await page.waitForLoadState('networkidle');
    await page.evaluate(() => {
        const canvas = window.aladin.view.catalogCanvas;
        let touches = [];
        // Put the fingers at {id: [x, y]}. The missing ones are lifted, in one event.
        window.touch = (fingers, end = 'touchend') => {
            const old = touches;
            touches = Object.entries(fingers).map(([identifier, [clientX, clientY]]) => ({ identifier, clientX, clientY, target: canvas }));
            const find = (list, { identifier }) => list.find(touch => touch.identifier === identifier);
            const send = (type, changedTouches) => changedTouches.length && canvas.dispatchEvent(Object.assign(
                new Event(type, { bubbles: true, cancelable: true }), { touches, targetTouches: touches, changedTouches }));
            send(end, old.filter(touch => !find(touches, touch)));
            send('touchstart', touches.filter(touch => !find(old, touch)));
            send('touchmove', touches.filter(touch => {
                const before = find(old, touch);
                return before && (before.clientX !== touch.clientX || before.clientY !== touch.clientY);
            }));
        };
        window.frames = async (n = 3) => {
            for (let i = 0; i < n; i++) await new Promise(requestAnimationFrame);
        };
    });
});

// The pixel where is now the sky position which was at from when action was called
const follow = (page: Page, from: number[]) => page.evaluate(from => {
    window.sky = window.aladin.pix2world(...from);
}, from);
const followed = (page: Page) => page.evaluate(() => [...window.aladin.world2pix(...window.sky)].map(Math.round));

test('the view follows the finger left after a pinch', async ({ page }) => {
    await page.evaluate(async () => {
        window.touch({ 1: [200, 250] });
        window.touch({ 1: [200, 250], 2: [300, 250] });
        window.touch({ 1: [150, 250], 2: [350, 250] });
        await window.frames();
        window.touch({ 2: [350, 250] });
        await window.frames();
    });
    await follow(page, [350, 250]);
    await page.evaluate(async () => {
        window.touch({ 2: [300, 280] });
        await window.frames();
    });
    expect(await followed(page)).toEqual([300, 280]);
});

test('a pinch continues with the two fingers left out of three', async ({ page }) => {
    const ratio = await page.evaluate(async () => {
        window.touch({ 1: [200, 250], 2: [300, 250], 3: [250, 400] });
        window.touch({ 1: [200, 250], 2: [300, 250] });
        const before = window.aladin.getZoomFactor();
        window.touch({ 1: [150, 250], 2: [350, 250] });
        return window.aladin.getZoomFactor() / before;
    });
    expect(ratio).toBeCloseTo(0.5, 6);
});

test('all the moves between two frames are applied', async ({ page }) => {
    await follow(page, [200, 200]);
    await page.evaluate(async () => {
        window.touch({ 1: [200, 200] });
        for (let i = 1; i <= 10; i++) window.touch({ 1: [200 + 10 * i, 200 + 5 * i] });
        await window.frames();
    });
    expect(await followed(page)).toEqual([300, 250]);
});

test('the view stays under the mouse at a low framerate', async ({ page }) => {
    await follow(page, [200, 200]);
    await page.evaluate(async () => {
        const send = (type, clientX, clientY) => window.aladin.view.catalogCanvas.dispatchEvent(
            new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY }));
        send('mousedown', 200, 200);
        // 4 moves per frame
        for (let i = 1; i <= 20; i++) {
            send('mousemove', 200 + 5 * i, 200 + 3 * i);
            if (i % 4 === 0) await window.frames(1);
        }
        await window.frames();
    });
    expect(await followed(page)).toEqual([300, 260]);
});

test('a pinch zooms but does not rotate when the north is locked up', async ({ page }) => {
    const [ratio, rotation] = await page.evaluate(() => {
        window.aladin.lockNorthUp = true;
        const before = window.aladin.getZoomFactor();
        window.touch({ 1: [200, 250], 2: [300, 250] });
        window.touch({ 1: [250, 150], 2: [250, 350] });
        window.touch({ 1: [251, 150], 2: [249, 350] });
        return [window.aladin.getZoomFactor() / before, window.aladin.getRotation()];
    });
    expect(ratio).toBeCloseTo(0.5, 2);
    expect(rotation).toBeCloseTo(0, 6);
});

test('a pinch only rotates from 7 degrees, also around 180 degrees and after a rotation', async ({ page }) => {
    const [small, large, next] = await page.evaluate(() => {
        const pinch = (...angles) => {
            for (const angle of angles) {
                const x = 50 * Math.cos(angle * Math.PI / 180), y = 50 * Math.sin(angle * Math.PI / 180);
                window.touch({ 1: [250 - x, 250 - y], 2: [250 + x, 250 + y] });
            }
            window.touch({});
            return window.aladin.getRotation();
        };
        return [pinch(179, 181, 182), pinch(0, 10, 30), pinch(0, 3, 5)];
    });
    expect(small).toBeCloseTo(0, 6);
    expect(Math.abs(large)).toBeCloseTo(20, 4);
    expect(next).toBeCloseTo(large, 6);
});

test('holding two fingers does not open the context menu', async ({ page }) => {
    const opened = await page.evaluate(async () => {
        let opened = 0;
        window.aladin.contextMenu = { _show: () => opened++, _hide() {} };
        window.touch({ 1: [200, 250] });
        window.touch({ 1: [200, 250], 2: [300, 250] });
        await new Promise(resolve => setTimeout(resolve, 1000));
        window.touch({});
        const two = opened;
        window.touch({ 1: [200, 250] });
        await new Promise(resolve => setTimeout(resolve, 1000));
        return [two, opened];
    });
    expect(opened).toEqual([0, 1]);
});

test('a cancelled touch stops the drag', async ({ page }) => {
    const dragging = await page.evaluate(() => {
        window.touch({ 1: [200, 200] });
        window.touch({ 1: [250, 200] });
        window.touch({}, 'touchcancel');
        return [window.aladin.view.dragging, window.aladin.view.realDragging];
    });
    expect(dragging).toEqual([false, false]);
});

test('a short drag does not take the speed of the previous one', async ({ page }) => {
    await page.evaluate(async () => {
        window.touch({ 1: [100, 200] });
        for (let i = 1; i <= 8; i++) {
            window.touch({ 1: [100 + 40 * i, 200] });
            await window.frames(1);
        }
        await window.frames();
        window.touch({});
        // Stops the inertia
        window.touch({ 1: [200, 200] });
        await window.frames();
    });
    await follow(page, [200, 200]);
    await page.evaluate(async () => {
        window.touch({ 1: [215, 200] });
        await window.frames();
        window.touch({});
        await window.frames(30);
    });
    expect(await followed(page)).toEqual([215, 200]);
});

test('a tap 10 px away from a source selects it once', async ({ page }) => {
    const calls = await page.evaluate(async () => {
        const { default: A } = await import('../src/js/A.js');
        const catalog = A.catalog({ name: 'Targets' });
        window.aladin.addCatalog(catalog);
        const source = A.source(...window.aladin.pix2world(300, 300));
        catalog.addSources([source]);
        await window.frames();
        const calls = [];
        window.aladin.on('objectClicked', object => calls.push(object ? 'source' : 'nothing'));
        window.aladin.on('click', () => calls.push('click'));
        window.touch({ 1: [310, 300] });
        await new Promise(resolve => setTimeout(resolve, 150));
        window.touch({});
        // The browser then sends the mouse events of the tap
        for (const type of ['mousemove', 'mousedown', 'mouseup']) {
            window.aladin.view.catalogCanvas.dispatchEvent(new MouseEvent(type, { bubbles: true, clientX: 310, clientY: 300 }));
        }
        return [...calls, source.isSelected];
    });
    expect(calls).toEqual(['source', 'click', true]);
});
