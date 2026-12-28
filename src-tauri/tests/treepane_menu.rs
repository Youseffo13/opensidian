// SPDX-License-Identifier: GPL-3.0-or-later
//! Right-click on empty space in the left sidebar file explorer (`#tree`):
//! runs the REAL `treePaneMenu` / `explorerCreateItems` / `createNoteInDir` /
//! `folderMenuFull` / `bmMenuItems` / `$("tree").oncontextmenu` from `ui/main.js`
//! together with the REAL `PM.folderMenu` / `sectionLayout` / `menuHook` /
//! `vault.getRoot()` from `ui/plugins/views.js` + `ui/plugins/api-vault.js` in
//! JavaScriptCore.
#![cfg(target_os = "linux")]

use javascriptcore::{ContextExt, ExceptionExt, ValueExt};
use std::path::PathBuf;

fn root() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..") }

fn read(rel: &str) -> String {
    let p = root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn func(src: &str, name: &str) -> String {
    let head = format!("\nfunction {name}(");
    let alt = format!("\nasync function {name}(");
    let start = src.find(&head).or_else(|| src.find(&alt))
        .unwrap_or_else(|| panic!("function {name} not in ui/main.js")) + 1;
    let b = src.as_bytes();
    let (mut i, mut depth, mut q, mut seen) = (start, 0i32, 0u8, false);
    while i < b.len() {
        let c = b[i];
        if q != 0 {
            if c == b'\\' { i += 2; continue; }
            if c == q { q = 0; }
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' { i += 1; }
            continue;
        } else if c == b'"' || c == b'\'' || c == b'`' {
            q = c;
        } else if c == b'{' {
            depth += 1; seen = true;
        } else if c == b'}' {
            depth -= 1;
            if seen && depth == 0 { return src[start..=i].to_string(); }
        }
        i += 1;
    }
    panic!("unbalanced function {name}");
}

fn tree_oncontextmenu_wiring(main_js: &str) -> String {
    let head = r#"$("tree").oncontextmenu = e => {"#;
    let start = main_js.find(head).unwrap_or_else(|| panic!("missing {head} in ui/main.js"));
    let tail = &main_js[start..];
    let end = tail.find("\n};").unwrap_or_else(|| panic!("unterminated tree.oncontextmenu")) + 3;
    tail[..end].to_string()
}

fn ctx() -> javascriptcore::Context {
    let ctx = javascriptcore::Context::new();
    let dom_stub = r#"
      var window = { __osApiParts: Object.create(null) };
      var globalThis = window;
      var Node = function Node() {};
      var Element = function Element() {};
      Element.prototype = Object.create(Node.prototype);
      var TextEncoder = function TextEncoder() { this.encode = function(s) { return new Uint8Array(String(s).length); }; };
      var TextDecoder = function TextDecoder() { this.decode = function() { return ''; }; };
      var URL = function URL() {};
      var URLSearchParams = function URLSearchParams() {};
      function mkClassList(el) {
        var set = new Set();
        return {
          add: function() { for (var i = 0; i < arguments.length; i++) set.add(arguments[i]); },
          remove: function() { for (var i = 0; i < arguments.length; i++) set.delete(arguments[i]); },
          contains: function(c) { return set.has(c); },
          toggle: function(c, force) {
            if (force === undefined) force = !set.has(c);
            if (force) set.add(c); else set.delete(c);
            return !!force;
          }
        };
      }
      function mkEl(tag) {
        var el = Object.create(Element.prototype);
        el.tagName = String(tag || 'DIV').toUpperCase();
        el.children = [];
        el.parentElement = null;
        el.dataset = {};
        el.style = {};
        el.hidden = false;
        el._text = '';
        el.classList = mkClassList(el);
        Object.defineProperty(el, 'className', {
          get: function() { return el._cn || ''; },
          set: function(v) {
            el._cn = String(v || '');
            el.classList = mkClassList(el);
            el._cn.split(/\s+/).filter(Boolean).forEach(function(c) { el.classList.add(c); });
          }
        });
        Object.defineProperty(el, 'textContent', {
          get: function() {
            return el._text + el.children.map(function(c) { return c.textContent; }).join('');
          },
          set: function(v) {
            el.children = [];
            el._text = String(v == null ? '' : v);
          }
        });
        Object.defineProperty(el, 'childElementCount', {
          get: function() { return el.children.length; }
        });
        el.appendChild = function(c) {
          c.parentElement = el;
          el.children.push(c);
          return c;
        };
        el.insertBefore = function(c, ref) {
          c.parentElement = el;
          var i = ref ? el.children.indexOf(ref) : -1;
          if (i < 0) el.children.push(c); else el.children.splice(i, 0, c);
          return c;
        };
        el.append = function() {
          for (var i = 0; i < arguments.length; i++) el.appendChild(arguments[i]);
        };
        el.remove = function() {
          if (el.parentElement) {
            var i = el.parentElement.children.indexOf(el);
            if (i >= 0) el.parentElement.children.splice(i, 1);
            el.parentElement = null;
          }
        };
        el.setAttribute = function(k, v) { el['attr_' + k] = String(v); };
        el.closest = function(sel) {
          var cls = sel.startsWith('.') ? sel.slice(1) : null;
          for (var cur = el; cur; cur = cur.parentElement) {
            if (cls && cur.classList && cur.classList.contains(cls)) return cur;
          }
          return null;
        };
        el.focus = function() { el._focused = true; };
        return el;
      }
      var document = {
        createElement: mkEl,
        querySelectorAll: function() { return []; },
        body: mkEl('BODY')
      };
      var treeEl = mkEl('DIV');
      treeEl.id = 'tree';
      var fnewEl = mkEl('DIV'); fnewEl.hidden = true;
      var fnameEl = mkEl('INPUT');
      var els = { tree: treeEl, fnew: fnewEl, fname: fnameEl };
      var $ = function(id) { return els[id] || mkEl('DIV'); };

      var state = { focused: { tabs: [], active: -1 } };
      var fg = function() { return state.focused; };
      var flushCalls = 0, refreshCalls = 0, loadCalls = 0;
      var existingNotes = new Set();
      var createdNotes = [];
      var createdCanvases = [];
      var closedCount = 0, placedMenus = [];
      var canvasRegistered = true;
      var CANVAS = { isRegistered: function() { return canvasRegistered; } };
      var I18N_MAP = null;
      var I18N = { m: function(s) { return (I18N_MAP && I18N_MAP[s]) || s; } };
      var PMENU = null;
      var flushSave = async function() { flushCalls++; };
      var createNote = async function(name) {
        if (existingNotes.has(name)) return 'exists';
        existingNotes.add(name);
        createdNotes.push(name);
        return 'ok';
      };
      var refreshTree = async function() { refreshCalls++; };
      var mkTab = function(name) { return { name: name }; };
      var loadActive = async function() { loadCalls++; };
      var tplOn = function() { return false; };
      var tplCreated = async function() {};
      var basesOn = function() { return false; };
      var BS_OFF = function() { return "Bases is turned off (Settings › Core plugins)"; };
      var menuIconEl = function() { return mkEl('SPAN'); };
      var menuIsDanger = function() { return false; };
      var cmdNewCanvas = function(dir) { createdCanvases.push(dir); };
      var closeMenu = function() { closedCount++; };
      var placeMenu = function(m, x, y) { placedMenus.push({ m: m, x: x, y: y }); };
      var treeSel = [];
      var treeSelClear = function() { treeSel = []; };
      var treeMultiMenu = function() { return false; };
      var bmTree = [];
    "#;
    ctx.evaluate(dom_stub);
    if let Some(e) = ctx.exception() { panic!("dom_stub failed: {}", e.to_str()); }

    // Load real plugin segments: core:events, fns:util, ui:modal, vault:model, workspace:workspace
    for file in [
        "ui/plugins/api-core.js",
        "ui/plugins/api-functions.js",
        "ui/plugins/api-ui.js",
        "ui/plugins/api-vault.js",
        "ui/plugins/views.js",
    ] {
        ctx.evaluate(&read(file));
        if let Some(e) = ctx.exception() { panic!("{file} failed to load: {}", e.to_str()); }
    }

    // Assemble the real segments needed for workspace "file-menu" + root TFolder
    let assemble = r#"
      var K = Object.create(null);
      K.host = { refresh: function() {} };
      K.be = { invoke: async function() { return []; } };
      K.st = { modelOn: false, filesOn: false, layoutReady: true, vaultName: 'TestVault' };
      K.exportClasses = Object.create(null);
      K.exportValues = Object.create(null);
      K.P = function() { return Promise.resolve(); };
      K.getLinkpath = function(s) { return s; };
      K.loadMoment = function() {};
      K.parseYaml = function() { return {}; };
      K.touch = function() {};
      K.installDom = function() {};
      K.setIcon = function() {};
      K.parseLinktext = function(s) { return { path: s, subpath: '' }; };
      K.resolveLink = function() { return null; };
      K.EA = null;
      K.bridge = {};
      K.views = { dock: function() { return null; }, ribbon: function() { return null; }, floating: function() { return null; }, mainRoot: function() { return null; }, iterateLeaves: function() {}, leavesOfType: function() { return []; }, lrKick: function() {} };
      K.FileView = function() {};
      K.MarkdownView = function() {};
      K.View = function() {};
      K.WorkspaceLeaf = function() {};
      K.focusedGroup = function() { return state.focused; };
      K.allGroups = function() { return [state.focused]; };
      K.groupFile = function() { return null; };
      K.leafFor = function() { return null; };

      for (var seg of ['core:events', 'fns:util', 'ui:modal', 'vault:model', 'workspace:workspace']) {
        window.__osApiParts[seg](K);
      }
    "#;
    ctx.evaluate(assemble);
    if let Some(e) = ctx.exception() { panic!("assemble failed: {}", e.to_str()); }

    // Load real menu functions + tree.oncontextmenu wiring from ui/main.js
    let main_js = read("ui/main.js");
    let cv_line = main_js.lines().find(|l| l.starts_with("const CV_FOLDERMENU_FULL = "))
        .expect("const CV_FOLDERMENU_FULL missing in ui/main.js");
    ctx.evaluate(&cv_line.replacen("const ", "var ", 1));
    if let Some(e) = ctx.exception() { panic!("CV_FOLDERMENU_FULL failed to load: {}", e.to_str()); }
    for f in ["bmMenuItems", "createNoteInDir", "explorerCreateItems", "folderMenuFull", "treePaneMenu", "folderMenu"] {
        ctx.evaluate(&func(&main_js, f));
        if let Some(e) = ctx.exception() { panic!("{f} failed to load: {}", e.to_str()); }
    }
    ctx.evaluate(&tree_oncontextmenu_wiring(&main_js));
    if let Some(e) = ctx.exception() { panic!("tree.oncontextmenu wiring failed: {}", e.to_str()); }
    ctx
}

fn ev(c: &javascriptcore::Context, js: &str) -> String {
    let v = c.evaluate(js).map(|v| v.to_str().to_string()).unwrap_or_default();
    if let Some(e) = c.exception() { panic!("{js}: threw {}", e.to_str()); }
    v
}

fn menu_summary(c: &javascriptcore::Context) -> String {
    ev(c, r#"(function() {
      var p = placedMenus[placedMenus.length - 1];
      if (!p) return 'NONE';
      var rows = p.m.children.map(function(ch) {
        return ch.classList.contains('sep') ? '---' : ch.textContent + (ch.classList.contains('dis') ? '[dis]' : '');
      });
      return (p.m.dataset.mt || '') + '@' + p.x + ',' + p.y + '|' + rows.join('|');
    })()"#)
}

#[test]
fn empty_sidebar_right_click_opens_creation_menu_and_wires_actions() {
    let c = ctx();
    // Right-click directly on empty #tree area
    let res = ev(&c, r#"(function() {
      var prevented = false, stopped = false;
      treeEl.oncontextmenu({
        target: treeEl,
        clientX: 42,
        clientY: 180,
        preventDefault: function() { prevented = true; },
        stopPropagation: function() { stopped = true; }
      });
      return prevented + ':' + stopped;
    })()"#);
    assert_eq!(res, "true:true");
    assert_eq!(
        menu_summary(&c),
        "treepane:@42,180|New note|New folder|New canvas|New base[dis]"
    );

    // Clicking "New folder" opens #fnew with empty value (vault root) and focuses #fname
    ev(&c, "placedMenus[0].m.children[1].onclick()");
    assert_eq!(ev(&c, "fnewEl.hidden + '|' + fnameEl.value + '|' + !!fnameEl._focused"), "false||true");

    // Clicking "New canvas" invokes cmdNewCanvas("")
    ev(&c, "placedMenus[0].m.children[2].onclick()");
    assert_eq!(ev(&c, "JSON.stringify(createdCanvases)"), r#"[""]"#);

    // "New base" is disabled with the missing-subsystem reason
    assert_eq!(
        ev(&c, "placedMenus[0].m.children[3]['attr_aria-disabled'] + '|' + placedMenus[0].m.children[3].title"),
        "true|Bases is turned off (Settings › Core plugins)"
    );

    // Clicking "New note" creates "Untitled", then "Untitled 1" on collision, and opens tabs
    ev(&c, "placedMenus[0].m.children[0].onclick()");
    assert_eq!(ev(&c, "JSON.stringify(createdNotes)"), r#"["Untitled"]"#);
    assert_eq!(ev(&c, "JSON.stringify(state.focused.tabs)"), r#"[{"name":"Untitled"}]"#);
    ev(&c, "placedMenus[0].m.children[0].onclick()");
    assert_eq!(ev(&c, "JSON.stringify(createdNotes)"), r#"["Untitled","Untitled 1"]"#);
    assert_eq!(ev(&c, "JSON.stringify(state.focused.tabs)"), r#"[{"name":"Untitled"},{"name":"Untitled 1"}]"#);
}

#[test]
fn empty_sidebar_menu_omits_new_canvas_when_canvas_plugin_disabled() {
    let c = ctx();
    ev(&c, "canvasRegistered = false;");
    ev(&c, r#"treeEl.oncontextmenu({
      target: treeEl, clientX: 10, clientY: 20,
      preventDefault: function() {}, stopPropagation: function() {}
    });"#);
    assert_eq!(
        menu_summary(&c),
        "treepane:@10,20|New note|New folder|New base[dis]"
    );
}

#[test]
fn right_click_on_row_or_without_vault_state_does_not_open_empty_menu() {
    let c = ctx();
    ev(&c, r#"(function() {
      var row = mkEl('DIV');
      row.className = 'trow folder';
      var label = mkEl('SPAN');
      label.className = 'tn';
      row.appendChild(label);
      treeEl.appendChild(row);
      treeEl.oncontextmenu({
        target: label, clientX: 15, clientY: 25,
        preventDefault: function() {}, stopPropagation: function() {}
      });
    })()"#);
    assert_eq!(ev(&c, "String(placedMenus.length)"), "0", "row click must not trigger treepane menu");

    // Clicking inside .tkids padding outside any .trow DOES open treepane menu
    ev(&c, r#"(function() {
      var kids = mkEl('DIV');
      kids.className = 'tkids';
      treeEl.appendChild(kids);
      treeEl.oncontextmenu({
        target: kids, clientX: 5, clientY: 99,
        preventDefault: function() {}, stopPropagation: function() {}
      });
    })()"#);
    assert_eq!(ev(&c, "String(placedMenus.length)"), "1");
    assert_eq!(
        menu_summary(&c),
        "treepane:@5,99|New note|New folder|New canvas|New base[dis]"
    );

    // Without an open vault (state == null), empty right-click does nothing
    ev(&c, "state = null; placedMenus = [];");
    ev(&c, r#"treeEl.oncontextmenu({
      target: treeEl, clientX: 5, clientY: 99,
      preventDefault: function() {}, stopPropagation: function() {}
    });"#);
    assert_eq!(ev(&c, "String(placedMenus.length)"), "0");
}

#[test]
fn empty_sidebar_menu_triggers_file_menu_on_root_tfolder_and_orders_sections() {
    let c = ctx();
    let check = ev(&c, r#"(function() {
      var seen = [];
      K.workspace.on('file-menu', function(menu, file, source) {
        seen.push({
          isFolder: file instanceof K.TFolder,
          isRoot: typeof file.isRoot === 'function' && file.isRoot(),
          path: file.path,
          hasVault: file.vault === K.vault,
          source: source
        });
        menu.addItem(function(it) {
          it.setTitle('New drawing').setSection('action-primary').onClick(function() {});
        });
        menu.addItem(function(it) {
          it.setTitle('Create new note from template').setSection('action').onClick(function() {});
        });
      });
      treeEl.oncontextmenu({
        target: treeEl, clientX: 30, clientY: 60,
        preventDefault: function() {}, stopPropagation: function() {}
      });
      return JSON.stringify(seen);
    })()"#);
    assert_eq!(
        check,
        r#"[{"isFolder":true,"isRoot":true,"path":"/","hasVault":true,"source":"file-explorer-context-menu"}]"#
    );
    // "New drawing" (action-primary) joins New note..New base without a separator;
    // "Create new note from template" (action) follows a separator.
    assert_eq!(
        menu_summary(&c),
        "treepane:@30,60|New note|New folder|New canvas|New base[dis]|New drawing|---|Create new note from template"
    );
}

#[test]
fn empty_sidebar_menu_appends_plugin_items_after_sep_in_non_english_locale() {
    let c = ctx();
    ev(&c, r#"(function() {
      I18N_MAP = {
        'New note': 'Nuova nota',
        'New folder': 'Nuova cartella',
        'New canvas': 'Nuova lavagna',
        'New base': 'Nuova base'
      };
      K.workspace.on('file-menu', function(menu) {
        menu.addItem(function(it) {
          it.setTitle('Plugin action').setSection('action-primary').onClick(function() {});
        });
      });
      treeEl.oncontextmenu({
        target: treeEl, clientX: 12, clientY: 34,
        preventDefault: function() {}, stopPropagation: function() {}
      });
    })()"#);
    assert_eq!(
        menu_summary(&c),
        "treepane:@12,34|Nuova nota|Nuova cartella|Nuova lavagna|Nuova base[dis]|---|Plugin action"
    );
}

#[test]
fn folder_row_menu_keeps_full_folder_items_and_subfolder_targets() {
    let c = ctx();
    ev(&c, r#"(function() {
      var prevented = false, stopped = false;
      folderMenu({
        clientX: 20, clientY: 40,
        preventDefault: function() { prevented = true; },
        stopPropagation: function() { stopped = true; }
      }, 'sub');
      if (!prevented || !stopped) throw new Error('expected preventDefault and stopPropagation');
    })()"#);
    assert_eq!(
        menu_summary(&c),
        "folder:sub@20,40|New note|New folder|New canvas|New base[dis]|---|Make a copy[dis]|Move folder to...|Search in folder[dis]|---|Bookmark|Copy path|---|Show in system explorer|---|Rename...|Delete"
    );
    ev(&c, "placedMenus[0].m.children[0].onclick()");
    assert_eq!(ev(&c, "JSON.stringify(createdNotes)"), r#"["sub/Untitled"]"#);
    ev(&c, "placedMenus[0].m.children[1].onclick()");
    assert_eq!(ev(&c, "fnameEl.value"), "sub/");
    ev(&c, "placedMenus[0].m.children[2].onclick()");
    assert_eq!(ev(&c, "JSON.stringify(createdCanvases)"), r#"["sub"]"#);
}

