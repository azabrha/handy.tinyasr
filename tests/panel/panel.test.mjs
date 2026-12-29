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
      lang: "auto", hotkey: "Ctrl+Shift+B", panel_hotkey: "Ctrl+Shift+M", cancel_hotkey: "Esc",
      autostart: "false", auto_stop: "2", after_stop: "paste", keep_clipboard: "false",
      press_after_paste: "false", press_keys: "Enter", hide_panel: "false",
      buttons: "record,copy,settings", beam: "4", auto_update: "true",
    },
    autoStopChoices: ["0", "1", "2", "3", "5"], beamChoices: ["1", "2", "4"],
    update: { version: "1.0.12", state: "idle", tag: "", detail: "", checkedAt: 0 },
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
  // There is no Paste button any more.
  assert.equal($("paste"), null);
});

test("Cancel shows only while something runs, in the place of Copy", () => {
  const { w, $, sent } = page();
  w.render(state({ text: "x" }));
  assert.equal($("cancel").hidden, true);
  assert.equal($("copy").hidden, false);
  assert.equal($("hint").textContent, "Ctrl+Shift+B");
  for (const over of [{ recording: true }, { busy: true }]) {
    w.render(state({ text: "x", ...over }));
    assert.equal($("cancel").hidden, false);
    assert.equal($("copy").hidden, true);
    assert.equal($("cancel").title, "Cancel (Esc)");
    assert.equal($("hint").textContent, "Esc cancels");
    $("cancel").click();
    assert.equal(sent.at(-1), "cancel");
    // Esc in the panel cancels while something runs.
    w.document.dispatchEvent(new w.KeyboardEvent("keydown", { key: "Escape" }));
    assert.equal(sent.at(-1), "cancel");
  }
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

test("a new recording leaves the settings and shows the text", () => {
  const { w, $, sent } = page();
  w.render(state());
  w.showSettings();
  w.render(state());
  assert.equal($("settings").hidden, false, "a render while idle keeps the settings");
  w.render(state({ recording: true }));
  assert.equal($("settings").hidden, true);
  assert.equal($("main").hidden, false);
  assert.equal(sent.at(-1), "view:main");
  // The settings can still be opened while the recording runs.
  w.showSettings();
  w.render(state({ recording: true, text: "x" }));
  assert.equal($("settings").hidden, false);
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
  for (const [key, name] of [
    ["hotkey", "Ctrl+Shift+B"],
    ["panel_hotkey", "Ctrl+Shift+M"],
    ["cancel_hotkey", "Esc"],
    ["press_keys", "Enter"],
  ]) {
    const b = q(`[data-hotkey=${key}]`);
    assert.deepEqual([...b.querySelectorAll("kbd")].map(k => k.textContent), name.split("+"));
    b.click();
    assert.equal(sent.at(-1), `record-hotkey:${key}`);
    w.render(state({ recordingHotkey: key }));
    // Esc is a valid cancel key, so it cannot stop the cancel recorder.
    assert.match(b.textContent, key === "cancel_hotkey" ? /^Press the new key/ : /Esc cancels/);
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
  $("autostart").click();
  assert.equal(sent.at(-1), "set:autostart=true");
  $("b-copy").click();
  assert.equal(sent.at(-1), "set:buttons=record,settings");
  for (const flag of ["press_after_paste", "keep_clipboard", "hide_panel"]) {
    $(flag).click();
    assert.equal(sent.at(-1), `set:${flag}=true`);
  }
  for (const mode of ["copy", "show", "paste"]) {
    w.document.querySelector(`#after_stop [data-value=${mode}]`).click();
    assert.equal(sent.at(-1), `set:after_stop=${mode}`);
  }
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
  assert.equal($("gear").hidden, true);
  assert.equal($("b-copy").checked, true);
  assert.equal($("b-record").checked, false);
  assert.equal($("b-paste"), null);
});

test("After stop shows only the options that fit, and says what will happen", () => {
  const { w, $, q } = page();
  const settings = over => state({ settings: { ...state().settings, ...over } });
  const visible = () => ["row-press", "row-keep", "row-hide", "row-show"].filter(id => !$(id).hidden);
  w.render(settings({}));
  assert.ok(q("#after_stop [data-value=paste]").classList.contains("on"));
  assert.deepEqual(visible(), ["row-press", "row-keep", "row-hide"]);
  assert.equal($("say").textContent, "After you stop: paste it into the app.");
  assert.ok(q("[data-hotkey=press_keys]").classList.contains("off"), "key box dim while off");
  w.render(settings({ press_after_paste: "true", press_keys: "Ctrl+Enter", keep_clipboard: "true", hide_panel: "true" }));
  assert.equal($("press_after_paste").checked, true);
  assert.ok(!q("[data-hotkey=press_keys]").classList.contains("off"));
  assert.equal($("say").textContent,
    "After you stop: paste it into the app, then press Ctrl+Enter, then keep it in the clipboard, then hide the panel.");
  w.render(settings({ after_stop: "copy", press_after_paste: "true", hide_panel: "true" }));
  assert.ok(q("#after_stop [data-value=copy]").classList.contains("on"));
  assert.deepEqual(visible(), ["row-hide"]);
  assert.equal($("say").textContent, "After you stop: copy it to the clipboard, then hide the panel.");
  w.render(settings({ after_stop: "show", hide_panel: "true" }));
  assert.deepEqual(visible(), ["row-show"]);
  assert.equal($("say").textContent, "After you stop: show it in the panel.");
  assert.equal($("hideHint").textContent, "Bring it back with Ctrl+Shift+M or the tray.");
});

test("Updates: every state has its text and button, and the button sends its action", () => {
  const { w, $, sent, errors } = page();
  const up = over => state({ update: { version: "1.0.12", state: "idle", tag: "", detail: "", checkedAt: 0, ...over } });
  const cases = [
    [{}, "Version 1.0.12", "Not checked yet.", "Check for updates", "update-check"],
    [{ state: "checking" }, "Version 1.0.12", "Checking for updates...", "Checking...", null],
    [{ state: "latest", checkedAt: 1798500000000 }, "Version 1.0.12", "\u2713 You have the latest version.", "Check for updates", "update-check"],
    [{ state: "available", tag: "v1.0.13" }, "Version 1.0.13 is available", "You have 1.0.12.", "Update now", "update-now"],
    [{ state: "downloading", tag: "v1.0.13", detail: "3.5" }, "Downloading 1.0.13...", "3.5 MB", "Cancel", "update-cancel"],
    [{ state: "installing", tag: "v1.0.13" }, "Installing 1.0.13...", "tinydict closes and opens again in a moment.", "Restarting...", null],
    [{ state: "needs-zip", tag: "v2.0.0" }, "Version 2.0.0 is available", "Download it from the release page.", "Open the page", "update-page"],
    [{ state: "failed", detail: "no connection to GitHub" }, "Version 1.0.12", "no connection to GitHub", "Try again", "update-check"],
    [{ version: "dev" }, "Development build (no updates)", "Not checked yet.", "Check for updates", "update-check"],
  ];
  for (const [over, title, info, label, action] of cases) {
    w.render(up(over));
    const name = JSON.stringify(over);
    assert.equal($("upTitle").textContent, title, name);
    if (info) assert.equal($("upInfo").textContent, info, name);
    assert.equal($("upBtn").textContent, label, name);
    assert.equal($("upBtn").disabled, action === null, name);
    if (action) {
      $("upBtn").click();
      assert.equal(sent.at(-1), action, name);
    }
    assert.equal($("upBar").hidden, over.state !== "downloading", name);
  }
  // A date, not "Not checked yet", after a check.
  w.render(up({ state: "idle", checkedAt: 1798500000000 }));
  assert.match($("upInfo").textContent, /^Last checked: /);
  assert.deepEqual(errors, []);
});

test("Updates: a line above the text tells about a new version; the switch saves", () => {
  const { w, $, sent } = page();
  w.render(state());
  assert.equal($("upNotice").hidden, true);
  assert.equal($("auto_update").checked, true);
  w.render(state({ update: { version: "1.0.12", state: "available", tag: "v1.0.13", detail: "", checkedAt: 1 } }));
  assert.equal($("upNotice").hidden, false);
  assert.equal($("upNoticeText").textContent, "Version 1.0.13 is available.");
  $("upNoticeBtn").click();
  assert.equal(sent.at(-1), "update-now");
  assert.equal($("upNotes").hidden, false);
  $("upNotes").click();
  assert.equal(sent.at(-1), "update-page");
  w.render(state({ update: { version: "1.0.12", state: "needs-zip", tag: "v2.0.0", detail: "", checkedAt: 1 } }));
  assert.equal($("upNoticeBtn").textContent, "Download");
  $("upNoticeBtn").click();
  assert.equal(sent.at(-1), "update-page");
  w.render(state({ update: { version: "1.0.12", state: "downloading", tag: "v1.0.13", detail: "1.0", checkedAt: 1 } }));
  assert.equal($("upNotice").hidden, true);
  $("auto_update").click();
  assert.equal(sent.at(-1), "set:auto_update=false");
});
