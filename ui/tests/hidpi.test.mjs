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

test("app columns are inherited from the list, including during transfers", () => {
  const ai = readFileSync(new URL("../src/ai.css", import.meta.url), "utf8");
  const sheet = new JSDOM(`<style>${ai}</style>`).window.document
    .styleSheets[0];
  const flatten = (rules) =>
    [...rules].flatMap((rule) =>
      rule.cssRules ? [rule, ...flatten(rule.cssRules)] : [rule],
    );
  const all = flatten([...rules, ...sheet.cssRules]);
  const grids = all.filter(
    (rule) =>
      /\.gridrow\b/.test(rule.selectorText) && rule.style.gridTemplateColumns,
  );
  assert.deepEqual(
    grids.map((rule) => rule.selectorText),
    [".gridrow"],
  );
  assert.equal(style(".gridrow").gridTemplateColumns, "var(--cols-apps)");
  assert.match(
    style(".app-list").getPropertyValue("--cols-apps"),
    /var\(--apps-actions\)/,
  );
  const withAi = all.filter(
    (rule) =>
      rule.selectorText?.includes(".ai-button") &&
      rule.style.getPropertyValue("--apps-actions"),
  );
  assert.ok(withAi.length);
  assert.ok(
    withAi.every((rule) => rule.selectorText.startsWith(".app-list:has(")),
  );
  assert.equal(style(".gridrow > .transfer", all).gridColumn, "4 / -2");
  assert.equal(style(".gridrow.transferring > .actions").display, "none");
});

test("versions, badges and action groups center independently of detail arrows", () => {
  for (const grid of ["gridrow", "skills-gridrow"]) {
    const apps = grid === "gridrow";
    const fixture = document.createElement("div");
    fixture.innerHTML = `
      <div class="${grid} legend">${"<span>Title</span>".repeat(5)}</div>
      <article class="item">
        <div class="${grid}">
          <span></span><span class="skill-entry-chips"></span>
          <div class="${apps ? "version-cell" : ""}"><div class="versions"></div></div>
          <span class="status"></span><div class="actions"></div><button class="icon"></button>
        </div>
      </article>`;
    document.body.append(fixture);
    const computed = (el) => document.defaultView.getComputedStyle(el);
    const headings = [...fixture.querySelectorAll(".legend > span")];
    for (const heading of headings.slice(apps ? 2 : 1)) {
      assert.equal(computed(heading).textAlign, "center");
    }
    const cell = (selector) => computed(fixture.querySelector(selector));
    assert.equal(cell(".item div > :nth-child(3)").textAlign, "center");
    assert.equal(
      cell(apps ? ".versions" : ".skill-entry-chips").justifyContent,
      "center",
    );
    assert.equal(cell(".status").justifySelf, "center");
    assert.equal(cell(".actions").justifyContent, "center");
    fixture.remove();
  }
});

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
    5 * parseInt(skills.style.gap) + 2 * parseInt(skills.style.paddingInline);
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
