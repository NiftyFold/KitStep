import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { JSDOM } from "jsdom";

const css = readFileSync(new URL("../src/style.css", import.meta.url), "utf8");
const { document } = new JSDOM(`<style>${css}</style>`, {
  url: "https://kitstep.test/",
}).window;
const rules = [...document.styleSheets[0].cssRules];
const style = (selector, source = rules) =>
  source.find((rule) => rule.selectorText === selector).style;

test("wide lists and settings share a centered column with their header", () => {
  assert.equal(style("main").getPropertyValue("--content-width"), "1380px");
  assert.equal(
    style("main:has(> .settings)").getPropertyValue("--content-width"),
    "920px",
  );
  assert.equal(style("main > *").width, "min(100%, var(--content-width))");
  assert.equal(style("main > *").marginInline, "auto");
  assert.equal(style("main").scrollbarGutter, "stable");
});

test("both drawers stay inside narrow viewports and grow to a reading width", () => {
  const [, cap, min, ratio, max] = style(".drawer")
    .width.match(/^min\((\d+)vw, clamp\((\d+)px, (\d+)vw, (\d+)px\)\)$/)
    .map(Number);
  for (const [width, expected] of [
    [360, 331],
    [860, 380],
    [960, 380],
    [1180, 401],
    [1920, 540],
    [2560, 540],
  ]) {
    const size = Math.min(
      (width * cap) / 100,
      Math.max(min, Math.min((width * ratio) / 100, max)),
    );
    assert.equal(Math.round(size), expected);
  }
});

test("small windows keep skill actions, add tabs and guide navigation accessible", () => {
  const compact = rules
    .filter((rule) => rule.conditionText === "(max-width: 1070px)")
    .flatMap((rule) => [...rule.cssRules]);
  const skills = compact.find((rule) =>
    rule.selectorText.includes(".skills-gridrow,"),
  );
  const columns = skills.style.gridTemplateColumns;
  // Count fixed tracks and minimums, leaving room for the flexible name column.
  const fixed = [...columns.matchAll(/(\d+)px/g)].reduce(
    (sum, m) => sum + Number(m[1]),
    0,
  );
  const spacing =
    4 * parseInt(skills.style.gap) + 2 * parseInt(skills.style.paddingInline);
  assert.ok(
    630 - fixed - spacing >= 230,
    "room for the name and directory at 860px",
  );
  assert.equal(style(".skills-gridrow .actions", compact).flexWrap, "nowrap");
  assert.equal(
    style(".add-mode-tabs").gridTemplateColumns,
    "repeat(3, minmax(0px, 1fr))",
  );
  assert.equal(style(".ob-body").overflowY, "auto");
  assert.equal(style("img.tile").objectFit, "scale-down");
});
