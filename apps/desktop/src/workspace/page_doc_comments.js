(function () {
  // A doc's comments (`page_comment_anchors.rs`), ported from the phone's `doc-comment-anchor.ts`. It reports the
  // selected passage with the text just before and after it, marks each open thread's passage, and says which mark
  // was clicked. Only the top document of a doc: a design or a deck pins with its own canvas.
  if (window.top !== window) return;
  var binding = "__nexusPageMessage";
  function root() {
    var main = document.querySelector("main.page-doc");
    if (main) return main;
    if (!document.body || document.querySelector("[data-artboard],[data-slide]")) return null;
    return document.body;
  }
  function send(data) {
    data.nexusDesign = 1;
    var call = window[binding];
    if (typeof call === "function") {
      try { call(JSON.stringify(data)); } catch (error) {}
    }
  }

  var previous = "", timer = 0;
  function report() {
    timer = 0;
    var doc = root();
    if (!doc) return;
    var data = { type: "quote" };
    var selection = window.getSelection();
    if (selection && selection.rangeCount && !selection.isCollapsed) {
      var range = selection.getRangeAt(0);
      var quote = range.toString();
      if (doc.contains(range.commonAncestorContainer) && quote.trim() && quote.length <= 2000) {
        var before = document.createRange();
        before.selectNodeContents(doc);
        before.setEnd(range.startContainer, range.startOffset);
        var after = document.createRange();
        after.selectNodeContents(doc);
        after.setStart(range.endContainer, range.endOffset);
        var box = range.getBoundingClientRect();
        data = {
          type: "quote", quote: quote, prefix: before.toString().slice(-200), suffix: after.toString().slice(0, 200),
          at: [Math.round(box.right), Math.round(box.bottom)]
        };
      }
    }
    var text = JSON.stringify(data);
    if (text === previous) return;
    previous = text;
    send(data);
  }
  function later() {
    if (timer) clearTimeout(timer);
    timer = setTimeout(report, 150);
  }
  document.addEventListener("selectionchange", later);
  window.addEventListener("scroll", later, true);
  window.addEventListener("resize", later);

  // The passage `anchor` names in `doc`: where its prefix and suffix match, else its first place; null when gone.
  function find(doc, anchor) {
    var walk = document.createTreeWalker(doc, NodeFilter.SHOW_TEXT);
    var nodes = [], text = "";
    while (walk.nextNode()) {
      var node = walk.currentNode, value = node.textContent || "";
      if (!value) continue;
      nodes.push({ node: node, index: text.length });
      text += value;
    }
    var first = -1, chosen = -1;
    for (var at = text.indexOf(anchor.quote); at !== -1; at = text.indexOf(anchor.quote, at + anchor.quote.length)) {
      if (first === -1) first = at;
      if ((!anchor.prefix || text.slice(0, at).endsWith(anchor.prefix)) &&
          (!anchor.suffix || text.startsWith(anchor.suffix, at + anchor.quote.length))) { chosen = at; break; }
    }
    var from = chosen === -1 ? first : chosen;
    if (from === -1) return null;
    var until = from + anchor.quote.length, start = null, end = null;
    for (var i = 0; i < nodes.length; i++) {
      if (nodes[i].index <= from) start = nodes[i];
      if (nodes[i].index < until) end = nodes[i];
    }
    if (!start || !end) return null;
    var range = document.createRange();
    range.setStart(start.node, from - start.index);
    range.setEnd(end.node, until - end.index);
    return range;
  }

  var marks = [], active = null, styled = false;
  function paint() {
    if (!window.Highlight || !window.CSS || !CSS.highlights) return;
    if (!styled && document.head) {
      var css = document.createElement("style");
      css.textContent = "::highlight(nexus-comment){text-decoration:underline 2px #E5B400;text-underline-offset:3px}" +
        "::highlight(nexus-comment-active){background-color:rgba(229,180,0,.28)}";
      document.head.append(css);
      styled = true;
    }
    var rest = new Highlight(), shown = new Highlight();
    marks.forEach(function (mark) { (mark.id === active ? shown : rest).add(mark.range); });
    CSS.highlights.set("nexus-comment", rest);
    CSS.highlights.set("nexus-comment-active", shown);
  }
  // The app sends the open threads' passages (JSON text): marks for those found, and the ids it could not find.
  window.__nexusMarkQuotes = function (text) {
    var doc = root();
    if (!doc) return [];
    var missing = [];
    marks = [];
    JSON.parse(text).forEach(function (anchor) {
      var range = find(doc, anchor);
      if (range) marks.push({ id: anchor.id, range: range });
      else missing.push(anchor.id);
    });
    paint();
    return missing;
  };
  // The app shows thread `id`: bring its passage into view and mark it.
  window.__nexusFocusQuote = function (id) {
    active = id;
    paint();
    for (var i = 0; i < marks.length; i++) {
      if (marks[i].id !== id) continue;
      var top = marks[i].range.getBoundingClientRect().top;
      window.scrollBy({ top: top - window.innerHeight / 3, behavior: "instant" });
      return true;
    }
    return false;
  };
  // A click on a mark opens its thread.
  document.addEventListener("click", function (event) {
    var selection = window.getSelection();
    if (!marks.length || (selection && !selection.isCollapsed) || !document.caretRangeFromPoint) return;
    var caret = document.caretRangeFromPoint(event.clientX, event.clientY);
    if (!caret) return;
    for (var i = 0; i < marks.length; i++) {
      try {
        if (marks[i].range.isPointInRange(caret.startContainer, caret.startOffset)) {
          return send({ type: "quote-open", id: marks[i].id, point: [Math.round(event.clientX), Math.round(event.clientY)] });
        }
      } catch (error) {}
    }
  }, true);
})();
