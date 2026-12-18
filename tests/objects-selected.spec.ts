import { test, expect } from '@playwright/test';

// The objectsSelected event must be fired once whenever the selection changes
// (https://github.com/cds-astro/aladin-lite/issues/445)

const SOURCES = {
    Meissa: [83.784490, 9.934156],
    Betel: [85.0, 6.0],
    Bellatrix: [81.282764, 6.349703],
};
const SOURCES_SET = Object.fromEntries(Object.keys(SOURCES).map((n) => [n, true]));
// A region inside the view, away from the UI buttons, containing the 3 sources
const REGION = [[80, 50], [520, 50], [520, 365], [80, 365]];
const VOID = [300, 380];

async function open(page, opts = {}) {
    await page.setViewportSize({width: 800, height: 600});
    await page.goto('http://localhost:5173/tests/objects-selected.html?opts=' + encodeURIComponent(JSON.stringify(opts)));
    await page.waitForFunction(() => window.aladin !== undefined);
    await page.waitForLoadState('networkidle');
}

// Returns the events received since the last call
const takeEvents = (page) => page.evaluate(() => window.events.splice(0));

// Returns the sorted names of the sources of each event
async function takeSourceNames(page) {
    const events = await takeEvents(page);
    return events.map((e) => e.flat().filter((n) => n in SOURCES_SET).sort());
}

const numSelected = (page) => page.evaluate(() => (window.aladin.view.selection || []).flat().length);

async function clickSource(page, name, withModifierKey = false) {
    const [x, y] = await page.evaluate(([ra, dec]) => Array.from(window.aladin.world2pix(ra, dec)), SOURCES[name]);
    if (withModifierKey) await page.keyboard.down('Meta');
    await page.mouse.click(x, y);
    if (withModifierKey) await page.keyboard.up('Meta');
}

async function drag(page, [x0, y0], [x1, y1]) {
    await page.mouse.move(x0, y0);
    await page.mouse.down();
    await page.mouse.move((x0 + x1) / 2, (y0 + y1) / 2, {steps: 5});
    await page.mouse.move(x1, y1, {steps: 5});
    await page.mouse.up();
}

async function drawPolygon(page) {
    for (const [x, y] of REGION) {
        await page.mouse.click(x, y);
        // The polygon FSM only accepts the finish event after a redraw
        await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    }
    // Click on the finish button
    await page.locator('.aladin-tooltip-container')
        .filter({hasText: 'Finish the selection'})
        .locator('> :first-child')
        .evaluate((btn) => btn.click());
}

const startSelect = (page, mode) => page.evaluate((m) => window.aladin.select(m), mode);

test('click selection', async ({ page }) => {
    await open(page);

    await clickSource(page, 'Meissa');
    expect(await takeEvents(page)).toEqual([[['Meissa']]]);

    // Add and remove a source with the modifier key
    await clickSource(page, 'Bellatrix', true);
    expect(await takeSourceNames(page)).toEqual([['Bellatrix', 'Meissa']]);
    await clickSource(page, 'Bellatrix', true);
    expect(await takeSourceNames(page)).toEqual([['Meissa']]);

    // Clicking in void clears the selection
    await page.mouse.click(...VOID);
    expect(await takeEvents(page)).toEqual([[]]);

    // Nothing selected: nothing changes
    await page.mouse.click(...VOID);
    expect(await takeEvents(page)).toEqual([]);
});

test('double click clears the selection', async ({ page }) => {
    await open(page);
    await clickSource(page, 'Meissa');
    await takeEvents(page);

    await page.mouse.dblclick(...VOID);
    expect(await takeEvents(page)).toEqual([[]]);
});

test('selection from the API', async ({ page }) => {
    await open(page);

    await page.evaluate(() => window.cat.select((s) => s.data.name === 'Betel'));
    expect(await takeEvents(page)).toEqual([[['Betel']]]);

    await page.evaluate(() => window.aladin.selectObjects(null));
    expect(await takeEvents(page)).toEqual([[]]);

    // Removing a catalog removes its sources from the selection
    await page.evaluate(() => window.cat.select((s) => s.data.name === 'Betel'));
    await takeEvents(page);
    await page.evaluate(() => window.aladin.removeLayer(window.cat));
    expect(await takeSourceNames(page)).toEqual([[]]);
});

test('rect selection without callback selects the objects', async ({ page }) => {
    await open(page);
    await startSelect(page, 'rect');
    await drag(page, REGION[0], REGION[2]);
    expect(await takeSourceNames(page)).toEqual([['Bellatrix', 'Betel', 'Meissa']]);
    expect(await numSelected(page)).toBeGreaterThanOrEqual(3);
});

test('circle selection without callback selects the objects', async ({ page }) => {
    await open(page);
    const [x, y] = await page.evaluate(([ra, dec]) => Array.from(window.aladin.world2pix(ra, dec)), SOURCES.Meissa);
    await startSelect(page, 'circle');
    await drag(page, [x, y], [x + 15, y]);
    expect(await takeSourceNames(page)).toEqual([['Meissa']]);
    expect(await numSelected(page)).toBe(1);
});

// Polygon selection finished with the finish button (ipyaladin use case)
test('polygon selection without callback selects the objects', async ({ page }) => {
    await open(page);
    await startSelect(page, 'poly');
    await drawPolygon(page);
    expect(await takeSourceNames(page)).toEqual([['Bellatrix', 'Betel', 'Meissa']]);
    expect(await numSelected(page)).toBeGreaterThanOrEqual(3);
});

test('selection with a user callback that does not select', async ({ page }) => {
    await open(page);
    await page.evaluate(() => {
        window.calls = 0;
        return window.aladin.select('rect', () => window.calls++);
    });
    await drag(page, REGION[0], REGION[2]);
    expect(await page.evaluate(() => window.calls)).toBe(1);
    expect(await takeEvents(page)).toEqual([]);
});

// As the context menu "Select sources" does: only one event is fired
test('selection with a user callback that selects', async ({ page }) => {
    await open(page);
    await page.evaluate(() => window.aladin.select('poly', (s) => window.aladin.view.selectObjects(s)));
    await drawPolygon(page);
    expect(await takeSourceNames(page)).toEqual([['Bellatrix', 'Betel', 'Meissa']]);
});

test('skewer selection', async ({ page }) => {
    await open(page, {selectionMode: 'skewer'});

    // Click inside the polygon of the graphic overlay
    const [x, y] = await page.evaluate(() => Array.from(window.aladin.world2pix(86.5, 9.5)));
    await page.mouse.click(x, y);
    expect(await takeEvents(page)).toEqual([[['Polyline']]]);
});

test('manual selection only fires the event', async ({ page }) => {
    await open(page, {manualSelection: true});

    await clickSource(page, 'Meissa');
    expect(await takeEvents(page)).toEqual([[['Meissa']]]);
    expect(await numSelected(page)).toBe(0);

    await startSelect(page, 'poly');
    await drawPolygon(page);
    expect(await takeSourceNames(page)).toEqual([['Bellatrix', 'Betel', 'Meissa']]);
    expect(await numSelected(page)).toBe(0);
});
