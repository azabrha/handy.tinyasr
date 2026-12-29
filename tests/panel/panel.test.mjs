// Checks the JavaScript of the panel page in jsdom: no OS, no window, no Rust.
// The app sends state with render(json) and reads messages from window.ipc.postMessage.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { JSDOM } from "jsdom";

const html = readFileSync(new URL("../../crates/app/src/panel.html", import.meta.url), "utf8");

function state(over = {}) {
  return {
    status: "Ready", error: false, text: "", recording: false, busy: false, recordingHotkey: "",
    settings: {
      lang: "auto", hotkey: "Ctrl+Shift+B", panel_hotkey: "Ctrl+Shift+M", autostart: "false",
      auto_stop: "2", after_stop: "paste", buttons: "record,copy,paste,settings", beam: "4",
    },
    autoStopChoices: ["0", "1", "2", "3", "5"], beamChoices: ["1", "2", "4"],
    ...over,
  };
}

/** A fresh page. Script errors fail the test at once. */
function page() {
  const sent = [];
  const errors = [];
  const dom = new JSDOM(html, {
    runScripts: "dangerously",
    beforeParse(w) {
      w.ipc = { postMessage: m => sent.push(m) };
      w.addEventListener("error", e => errors.push(e.message));
    },
  });
  const w = dom.window;
  const $ = id => w.document.getElementById(id);
  const q = sel => w.document.querySelector(sel);
  return { w, $, q, sent, errors };
}

test("the page asks for the state when it loads", () => {
  const { sent, errors } = page();
  assert.deepEqual(sent, ["ready"]);
  assert.deepEqual(errors, []);
});

test("the hint shows only when idle and empty; the button says Listen or Stop", () => {
  const { w, $ } = page();
  w.render(state());
  assert.equal($("text").dataset.empty, "Press Ctrl+Shift+B and speak.");
  assert.equal($("recLabel").textContent, "Listen");
  w.render(state({ recording: true }));
  assert.equal($("text").dataset.empty, "");
  assert.equal($("recLabel").textContent, "Stop");
  assert.equal($("copy").disabled, true);
  w.render(state({ busy: true }));
  assert.equal($("text").dataset.empty, "");
  assert.equal($("record").disabled, true);
  w.render(state({ text: "سلام" }));
  assert.equal($("text").textContent, "سلام");
  assert.equal($("copy").disabled, false);
  assert.equal($("paste").disabled, false);
});

test("the hide button names the panel hotkey and sends close; Esc too", () => {
  const { w, $, sent } = page();
  w.render(state());
  assert.equal($("close").title, "Hide (Ctrl+Shift+M)");
  $("close").click();
  w.document.dispatchEvent(new w.KeyboardEvent("keydown", { key: "Escape" }));
  assert.deepEqual(sent.slice(-2), ["close", "close"]);
});

test("gear, Back and window.showSettings switch the view and resize the window", () => {
  const { w, $, sent, errors } = page();
  w.render(state());
  $("gear").click();
  assert.equal($("settings").hidden, false);
  assert.equal($("main").hidden, true);
  assert.equal($("back").hidden, false);
  assert.equal($("gear").hidden, true);
  assert.equal(sent.at(-1), "view:settings");
  w.render(state());
  assert.equal($("gear").hidden, true, "a render keeps the gear hidden in the settings");
  $("back").click();
  assert.equal($("settings").hidden, true);
  assert.equal($("main").hidden, false);
  assert.equal($("gear").hidden, false);
  assert.equal(sent.at(-1), "view:main");
  // The tray's Settings item calls this (it once called itself without end).
  w.showSettings();
  assert.equal($("settings").hidden, false);
  assert.deepEqual(errors, []);
});

test("the side menu shows one category at a time", () => {
  const { w, $, q } = page();
  w.render(state());
  w.showSettings();
  for (const name of ["general", "recording", "shortcuts", "panel"]) {
    q(`[data-pane=${name}]`).click();
    for (const other of ["general", "recording", "shortcuts", "panel"]) {
      assert.equal($(other).hidden, other !== name, `${other} while ${name} is chosen`);
    }
    assert.ok(q(`[data-pane=${name}]`).classList.contains("on"));
  }
});

test("shortcuts show their keys and record new ones", () => {
  const { w, q, sent } = page();
  w.render(state());
  for (const [key, name] of [["hotkey", "Ctrl+Shift+B"], ["panel_hotkey", "Ctrl+Shift+M"]]) {
    const b = q(`[data-hotkey=${key}]`);
    assert.deepEqual([...b.querySelectorAll("kbd")].map(k => k.textContent), name.split("+"));
    b.click();
    assert.equal(sent.at(-1), `record-hotkey:${key}`);
    w.render(state({ recordingHotkey: key }));
    assert.match(b.textContent, /^Press new keys/);
    assert.ok(b.classList.contains("wait"));
  }
  // No quick picks: the recorder is the only way to choose a key.
  assert.equal(q("#hotkey"), null);
});

test("every control sends its setting", () => {
  const { w, $, sent } = page();
  w.render(state());
  const change = (el, value) => {
    if (value !== undefined) el.value = value;
    el.dispatchEvent(new w.Event("change", { bubbles: true }));
  };
  change($("lang"), "fa");
  assert.equal(sent.at(-1), "set:lang=fa");
  change($("beam"), "1");
  assert.equal(sent.at(-1), "set:beam=1");
  change($("auto_stop"), "0");
  assert.equal(sent.at(-1), "set:auto_stop=0");
  change($("after_stop"), "show");
  assert.equal(sent.at(-1), "set:after_stop=show");
  $("autostart").click();
  assert.equal(sent.at(-1), "set:autostart=true");
  $("b-copy").click();
  assert.equal(sent.at(-1), "set:buttons=record,paste,settings");
  assert.deepEqual([...$("beam").options].map(o => o.textContent),
    ["Less accurate (beam 1)", "Beam 2", "Default (beam 4)"]);
  assert.deepEqual([...$("auto_stop").options].map(o => o.textContent),
    ["Off", "1 s", "2 s", "3 s", "5 s"]);
});

test("hidden buttons follow the buttons setting", () => {
  const { w, $ } = page();
  w.render(state({ settings: { ...state().settings, buttons: "copy" } }));
  assert.equal($("record").hidden, true);
  assert.equal($("copy").hidden, false);
  assert.equal($("paste").hidden, true);
  assert.equal($("gear").hidden, true);
  assert.equal($("b-copy").checked, true);
  assert.equal($("b-record").checked, false);
});
