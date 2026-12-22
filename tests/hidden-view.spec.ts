import { test, expect } from '@playwright/test';

const open = async page => {
    // A view of 512 x 512 px with fov: 2
    await page.goto('http://localhost:5173/tests/export-animation-loop.html');
    await page.waitForFunction(() => window.aladin);
    await page.evaluate(() => {
        window.show = visible => {
            document.getElementById('aladin-lite-div')!.style.display = visible ? '' : 'none';
            return new Promise(resolve => setTimeout(resolve, 300));
        };
        window.zooms = [];
        window.aladin.on('zoomChanged', fov => window.zooms.push(fov));
    });
};

test('a view keeps its field of view while it is hidden', async ({ page }) => {
    await open(page);
    const fovs = await page.evaluate(async () => {
        await window.show(true);
        window.zooms.length = 0;
        await window.show(false);
        const hidden = window.aladin.getFoV()[0];
        await window.show(true);
        return [hidden, window.aladin.getFoV()[0], ...window.zooms];
    });
    for (const fov of fovs) expect(fov).toBeCloseTo(2, 4);
});

test('a field of view set while the view is hidden is there when it is shown', async ({ page }) => {
    await open(page);
    const fov = await page.evaluate(async () => {
        await window.show(true);
        await window.show(false);
        window.aladin.setFoV(5);
        await window.show(true);
        return window.aladin.getFoV()[0];
    });
    expect(fov).toBeCloseTo(5, 4);
});

test('a view created in a hidden container opens with the fov option', async ({ page }) => {
    await page.addInitScript(() => document.addEventListener('DOMContentLoaded', () => {
        document.getElementById('aladin-lite-div')!.style.display = 'none';
    }));
    await open(page);
    const [hidden, shown] = await page.evaluate(async () => {
        await window.show(false);
        const hidden = window.aladin.getFoV()[0];
        await window.show(true);
        return [hidden, window.aladin.getFoV()[0]];
    });
    expect(hidden).toBeCloseTo(2, 4);
    expect(shown).toBeCloseTo(2, 4);
});

test('a collapsed view keeps its field of view and leaves the content below free', async ({ page }) => {
    await open(page);
    for (const side of ['height', 'width']) {
        const { collapsed, top, fov, shown } = await page.evaluate(async side => {
            const div = document.getElementById('aladin-lite-div')!;
            const button = document.createElement('button');
            button.style.cssText = 'display: block; width: 512px; height: 400px';
            div.after(button);
            const collapse = size => {
                div.style[side] = size;
                return new Promise(resolve => setTimeout(resolve, 300));
            };
            const sizes = () => [...div.querySelectorAll('canvas.aladin-imageCanvas, canvas.aladin-catalogCanvas')]
                .map(canvas => canvas.getBoundingClientRect()[side]);
            window.aladin.setFoV(2);
            await collapse('0px');
            const collapsed = sizes();
            // The center of the full view
            const top = document.elementFromPoint(264, 264)!.tagName;
            window.aladin.setFoV(5);
            await collapse('512px');
            button.remove();
            return { collapsed, top, fov: window.aladin.getFoV()[0], shown: sizes() };
        }, side);
        expect(collapsed).toEqual([0, 0]);
        expect(top).not.toBe('CANVAS');
        expect(fov).toBeCloseTo(5, 4);
        expect(shown).toEqual([512, 512]);
    }
});
