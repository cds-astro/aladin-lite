import { test, expect } from '@playwright/test';

test.beforeEach(async ({ page }) => {
    await page.goto('http://localhost:5173/tests/zoom-factor.html');
    await page.waitForFunction(() => window.aladin?.getZoomFactor() > 0);
    await page.waitForLoadState('networkidle');
});

test('the sources with the catalog style are stroked by groups of 200', async ({ page }) => {
    const calls = await page.evaluate(async () => {
        const { default: A } = await import('../src/js/A.js');
        const { aladin } = window;
        const catalog = A.catalog({ shape: 'square', color: 'yellow' });
        aladin.addCatalog(catalog);
        const sources = Array.from({ length: 2500 }, (_, i) =>
            A.source(...aladin.pix2world(10 + 9 * (i % 50), 10 + 9 * Math.floor(i / 50))));
        // These ones have their own style
        sources[0].setColor('red');
        sources[1].setShape('circle');
        sources[2].setSize(20);
        catalog.addSources(sources);

        const { catalogCtx } = aladin.view;
        const calls = { stroke: 0, drawImage: 0 };
        for (const name of ['stroke', 'drawImage']) {
            const method = catalogCtx[name];
            catalogCtx[name] = function (...args) {
                calls[name]++;
                return method.apply(this, args);
            };
        }
        catalog.draw(catalogCtx, aladin.view.width, aladin.view.height);
        return calls;
    });
    expect(calls).toEqual({ stroke: 13, drawImage: 3 });
});

for (const shape of ['plus', 'cross', 'rhomb', 'triangle', 'circle', 'square']) {
    test('a ' + shape + ' covers the same pixels when it is grouped or drawn alone', async ({ page }) => {
        const boxes = await page.evaluate(async shape => {
            const { default: A } = await import('../src/js/A.js');
            const { aladin } = window;
            const { catalogCtx, width, height } = aladin.view;
            const ratio = catalogCtx.canvas.width / width;
            // The box around the marker of a source in the center, in CSS pixels
            const box = own => {
                const catalog = A.catalog({ shape, color: 'yellow', sourceSize: 20 });
                aladin.addCatalog(catalog);
                const source = A.source(...aladin.pix2world(200, 200));
                own && source.setColor('yellow');
                catalog.addSources([source]);
                catalogCtx.clearRect(0, 0, width, height);
                catalog.draw(catalogCtx, width, height);
                aladin.removeOverlay(catalog);
                const size = Math.round(60 * ratio), start = Math.round(170 * ratio);
                const { data } = catalogCtx.getImageData(start, start, size, size);
                const xs = [], ys = [];
                for (let i = 0; i < size * size; i++) {
                    if (data[4 * i + 3] > 127) {
                        xs.push(i % size);
                        ys.push(Math.floor(i / size));
                    }
                }
                return [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)].map(v => v / ratio);
            };
            return { grouped: box(false), alone: box(true) };
        }, shape);
        expect(boxes.alone.every(Number.isFinite)).toBe(true);
        // A marker drawn alone is clipped by its square, not a grouped one: its corners go up to 2 px further
        boxes.alone.forEach((side, i) => expect(Math.abs(boxes.grouped[i] - side)).toBeLessThanOrEqual(2));
    });
}
