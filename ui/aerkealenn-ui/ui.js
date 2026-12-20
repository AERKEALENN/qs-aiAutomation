/* ==========================================================================
   AERKEALENN UI · 渐进增强行为
   --------------------------------------------------------------------------
   只处理“CSS 做不到”的部分：标签页切换、菜单收起、滑块数值、打开对话框、轻提示。
   全部通过 data-* 触发，不依赖任何框架。

     <div class="ui-tabs" data-tabs> ... </div>
     <div class="ui-tabs ui-tabs--vertical" data-tabs> ... </div>
     <details class="ui-menu"> ... </details>
     <input class="ui-slider__input" type="range" data-suffix="%">
     <textarea class="ui-textarea ui-textarea--widen" rows="1" wrap="off">...</textarea>
     <article data-ui-reveal>...</article>        滚动进入时渐显     <article data-ui-reveal="left" data-ui-reveal-delay="80">...</article>
     <button data-dialog-open>...</button>           就近找同级 <dialog>
     <button data-dialog-open="#settings">...</button>指定选择器
     <button data-dialog-close>...</button>
     <button data-toast="已保存">...</button>
     <button data-toast="失败" data-toast-type="danger">...</button>
   ========================================================================== */

(function () {
  "use strict";

  /* ---------------------------------------------------------------- 标签页 */

  function selectTab(root, tab) {
    var tabs = Array.prototype.slice.call(
      root.querySelectorAll(".ui-tabs__tab")
    );
    var panels = Array.prototype.slice.call(
      root.querySelectorAll(".ui-tabs__panel")
    );
    var index = tabs.indexOf(tab);
    if (index < 0) return;

    tabs.forEach(function (item, i) {
      item.setAttribute("aria-selected", i === index ? "true" : "false");
      item.tabIndex = i === index ? 0 : -1;
    });

    panels.forEach(function (panel, i) {
      panel.hidden = i !== index;
    });
  }

  /* ---------------------------------------------------------------- 对话框 */

  function findDialog(opener) {
    var selector = opener.getAttribute("data-dialog-open");
    if (selector) {
      try {
        return document.querySelector(selector);
      } catch (error) {
        return null;
      }
    }

    var scope = opener.closest("[data-demo]") || opener.parentElement;
    return scope ? scope.querySelector("dialog") : null;
  }

  /* 关闭时先播一遍模糊上移，再把 open 摘掉；ESC 和点遮罩也走同一条路。 */
  function closeDialog(dialog) {
    if (!dialog || dialog.tagName !== "DIALOG" || !dialog.open) return;
    if (dialog.classList.contains("is-closing")) return;

    if (reduceMotion) {
      dialog.close();
      return;
    }

    dialog.classList.add("is-closing");
    window.setTimeout(function () {
      if (!dialog.classList.contains("is-closing")) return;
      dialog.classList.remove("is-closing");
      if (dialog.open) dialog.close();
    }, 220);
  }

  /* ------------------------------------------------------------------ 提示 */

  var toastHost = null;

  function ensureToastHost() {
    if (toastHost) return toastHost;

    toastHost = document.createElement("div");
    toastHost.className = "ui-toast-host";
    toastHost.setAttribute("aria-live", "polite");
    toastHost.setAttribute("aria-atomic", "false");

    if (typeof toastHost.showPopover === "function") {
      toastHost.setAttribute("popover", "manual");
    }

    document.body.appendChild(toastHost);
    return toastHost;
  }

  function toast(message, type) {
    if (!message) return;

    var host = ensureToastHost();
    var node = document.createElement("div");
    node.className = "ui-toast" + (type ? " ui-toast--" + type : "");

    var mark = document.createElement("span");
    mark.className = "ui-toast__mark";
    mark.setAttribute("aria-hidden", "true");

    var text = document.createElement("span");
    text.className = "ui-toast__text";
    text.textContent = message;

    node.appendChild(mark);
    node.appendChild(text);
    host.appendChild(node);

    if (typeof host.showPopover === "function") {
      try {
        if (!host.matches(":popover-open")) host.showPopover();
      } catch (error) {
        /* 浏览器不支持 popover 时退回普通 fixed 定位 */
      }
    }

    window.setTimeout(function () {
      node.classList.add("is-leaving");
      window.setTimeout(function () {
        node.remove();
        if (!host.children.length && typeof host.hidePopover === "function") {
          try {
            host.hidePopover();
          } catch (error) {
            /* 已经关闭时忽略 */
          }
        }
      }, 220);
    }, 2600);
  }

  /* -------------------------------------------------------------- 全局事件 */

  document.addEventListener("click", function (event) {
    var opener = event.target.closest("[data-dialog-open]");
    if (opener) {
      event.preventDefault();
      var dialog = findDialog(opener);
      if (dialog && !dialog.open) dialog.showModal();
      return;
    }

    var closer = event.target.closest("[data-dialog-close]");
    if (closer) {
      event.preventDefault();
      var parentDialog = closer.closest("dialog");
      if (parentDialog) closeDialog(parentDialog);
      return;
    }

    var tab = event.target.closest(".ui-tabs__tab");
    if (tab) {
      event.preventDefault();
      var tabsRoot = tab.closest("[data-tabs]");
      if (tabsRoot) selectTab(tabsRoot, tab);
      return;
    }

    var toastTrigger = event.target.closest("[data-toast]");
    if (toastTrigger) {
      event.preventDefault();
      toast(
        toastTrigger.getAttribute("data-toast"),
        toastTrigger.getAttribute("data-toast-type")
      );
    }
  });

  document.addEventListener("keydown", function (event) {
    var tab = event.target.closest(".ui-tabs__tab");
    if (!tab) return;

    var key = event.key;
    var tabsRoot = tab.closest("[data-tabs]");
    if (!tabsRoot) return;

    var tablist = tab.closest('[role="tablist"]');
    var vertical =
      tabsRoot.classList.contains("ui-tabs--vertical") ||
      (tablist && tablist.getAttribute("aria-orientation") === "vertical");
    var isPrev = key === "ArrowLeft" || (vertical && key === "ArrowUp");
    var isNext = key === "ArrowRight" || (vertical && key === "ArrowDown");
    var isHome = key === "Home";
    var isEnd = key === "End";
    if (!isPrev && !isNext && !isHome && !isEnd) return;

    var tabs = Array.prototype.slice.call(
      tabsRoot.querySelectorAll(".ui-tabs__tab")
    );
    var index = tabs.indexOf(tab);
    if (index < 0) return;

    event.preventDefault();
    var nextIndex = index;
    if (isPrev) nextIndex = (index - 1 + tabs.length) % tabs.length;
    if (isNext) nextIndex = (index + 1) % tabs.length;
    if (isHome) nextIndex = 0;
    if (isEnd) nextIndex = tabs.length - 1;

    selectTab(tabsRoot, tabs[nextIndex]);
    tabs[nextIndex].focus();
  });

  /* -------------------------------------------------------------- 下拉菜单 */
  /* 原生 details 负责语义和键盘；这里补上开合过渡、点击外部、Esc 和选中后收起。 */

  var detailsTimers = new WeakMap();

  function detailsPanel(details) {
    var node = details.firstElementChild;
    while (node && node.tagName === "SUMMARY") {
      node = node.nextElementSibling;
    }
    return node;
  }

  function clearDetailsTimer(details) {
    var timer = detailsTimers.get(details);
    if (!timer) return;
    window.clearTimeout(timer);
    detailsTimers.delete(details);
  }

  function setDetailsTimer(details, fn, delay) {
    clearDetailsTimer(details);
    detailsTimers.set(
      details,
      window.setTimeout(function () {
        detailsTimers.delete(details);
        fn();
      }, delay)
    );
  }

  function finishDetails(details) {
    details.classList.remove("is-opening", "is-closing");
    var panel = detailsPanel(details);
    if (panel) panel.style.removeProperty("--ui-panel-height");
  }

  /* 已经展开的面板也走一遍入场，用于首屏预览和滚动进入的卡片。 */
  function playDetailsOpen(details) {
    if (!details || !details.open || reduceMotion) return;

    var panel = detailsPanel(details);
    if (!panel) return;

    clearDetailsTimer(details);
    details.classList.remove("is-closing");
    panel.style.setProperty("--ui-panel-height", panel.scrollHeight + "px");
    details.classList.remove("is-opening");
    void details.offsetWidth;
    details.classList.add("is-opening");

    setDetailsTimer(details, function () {
      finishDetails(details);
    }, 360);
  }

  function openDetails(details) {
    if (!details) return;
    if (details.open) {
      playDetailsOpen(details);
      return;
    }

    details.classList.remove("is-closing");
    details.open = true;
    playDetailsOpen(details);
  }

  function closeDetails(details, after) {
    if (!details) return;

    if (!details.open) {
      finishDetails(details);
      if (after) after();
      return;
    }

    if (reduceMotion) {
      details.open = false;
      finishDetails(details);
      if (after) after();
      return;
    }

    if (details.classList.contains("is-closing")) {
      if (after) after();
      return;
    }

    var panel = detailsPanel(details);
    if (!panel) {
      details.open = false;
      if (after) after();
      return;
    }

    clearDetailsTimer(details);
    details.classList.remove("is-opening");
    panel.style.setProperty("--ui-panel-height", panel.scrollHeight + "px");
    details.classList.add("is-closing");

    setDetailsTimer(details, function () {
      details.open = false;
      details.classList.remove("is-closing");
      panel.style.removeProperty("--ui-panel-height");
      if (after) after();
    }, 240);
  }

  /* 首屏或详情渲染后，让原本就展开的面板补一次开场动画。 */
  function playDetails(root) {
    if (reduceMotion) return;

    var scope = root || document;
    var nodes = Array.prototype.slice.call(
      scope.querySelectorAll(
        "details.ui-menu[open], details.ui-accordion[open]"
      )
    );

    if (
      scope.nodeType === 1 &&
      scope.matches &&
      scope.matches("details.ui-menu[open], details.ui-accordion[open]")
    ) {
      nodes.push(scope);
    }

    nodes.forEach(playDetailsOpen);
  }

  function closeMenus(except) {
    Array.prototype.forEach.call(
      document.querySelectorAll(
        "details.ui-menu[open], details.ui-menu.is-closing"
      ),
      function (menu) {
        if (menu !== except) closeDetails(menu);
      }
    );
  }

  document.addEventListener("click", function (event) {
    var menu = event.target.closest(".ui-menu");
    if (!menu) {
      closeMenus(null);
      return;
    }

    closeMenus(menu);

    if (event.target.closest(".ui-menu__item")) {
      var trigger = menu.querySelector(".ui-menu__trigger");
      if (trigger) trigger.focus();
      closeDetails(menu);
    }
  });

  document.addEventListener("keydown", function (event) {
    if (event.key !== "Escape") return;

    var menu = event.target.closest(".ui-menu");
    if (menu && !menu.open) menu = null;
    if (!menu) menu = document.querySelector("details.ui-menu[open]");
    if (!menu) return;

    event.preventDefault();
    var trigger = menu.querySelector(".ui-menu__trigger");
    if (trigger) trigger.focus();
    closeDetails(menu);
  });

  /* 菜单内用上下方向键移动，Home / End 跳到首尾。 */
  document.addEventListener("keydown", function (event) {
    var menu = event.target.closest(".ui-menu");
    if (!menu || !menu.open) return;

    var key = event.key;
    var isNext = key === "ArrowDown";
    var isPrev = key === "ArrowUp";
    var isHome = key === "Home";
    var isEnd = key === "End";
    if (!isNext && !isPrev && !isHome && !isEnd) return;

    var items = Array.prototype.slice.call(
      menu.querySelectorAll(".ui-menu__item:not(:disabled)")
    );
    if (!items.length) return;

    var index = items.indexOf(document.activeElement);
    var next = -1;
    if (isNext) next = index < 0 ? 0 : (index + 1) % items.length;
    if (isPrev) {
      next = index < 0 ? items.length - 1 : (index - 1 + items.length) % items.length;
    }
    if (isHome) next = 0;
    if (isEnd) next = items.length - 1;
    if (next < 0) return;

    event.preventDefault();
    items[next].focus();
  });

  /* 焦点离开菜单后收起，避免 Tab 出去还留着一块浮层。 */
  document.addEventListener("focusin", function (event) {
    closeMenus(event.target.closest(".ui-menu"));
  });

  /* 接管菜单和折叠面板的 summary 点击，让打开和关闭都有过渡。
     原生切换是瞬间的，关闭时没有时间播放离场动画。 */
  document.addEventListener("click", function (event) {
    var summary = event.target.closest("summary");
    if (!summary) return;

    var details = summary.parentElement;
    if (
      !details ||
      details.tagName !== "DETAILS" ||
      (!details.classList.contains("ui-menu") &&
        !details.classList.contains("ui-accordion"))
    ) {
      return;
    }

    if (event.defaultPrevented) return;
    event.preventDefault();

    if (details.classList.contains("is-closing")) {
      openDetails(details);
    } else if (details.open) {
      closeDetails(details);
    } else {
      openDetails(details);
    }
  });

  /* ---------------------------------------------------------------- 滑块 */
  /* 原生 range 只移动把手；这里把当前值同步到右侧文字。 */

  function syncSlider(input) {
    var root = input.closest(".ui-slider");
    var output = root ? root.querySelector(".ui-slider__value") : null;
    if (!output) return;
    output.textContent =
      input.value + (input.getAttribute("data-suffix") || "");
  }

  document.addEventListener("input", function (event) {
    var input = event.target.closest(".ui-slider__input");
    if (input) syncSlider(input);
  });

  Array.prototype.forEach.call(
    document.querySelectorAll(".ui-slider__input"),
    syncSlider
  );

  /* ------------------------------------------------------ 单行加宽多行文本 */
  /* 从一行起步；内容变长时先量出 scrollWidth 再横向加宽，换行时按
     scrollHeight 纵向增高。两个方向都交给 CSS 的 min / max 夹住，
     超过 --ui-textarea-grow-max / --ui-textarea-grow-max-height 后滚动。 */

  function syncWidenTextarea(area) {
    if (!area) return;

    if (area.getAttribute("wrap") !== "off") area.setAttribute("wrap", "off");
    if (area.rows !== 1) area.rows = 1;

    if (!area.value) {
      area.style.removeProperty("width");
      area.style.removeProperty("height");
      return;
    }

    /* 横向：先量出最长一行；宽度不够就展开，内容变短时再收回。 */
    if (area.scrollWidth > area.clientWidth + 1) {
      area.style.width = area.scrollWidth + 2 + "px";
    } else {
      var scrollLeft = area.scrollLeft;
      area.style.width = "0px";
      var width = area.scrollWidth + 2;
      area.style.width = width + "px";
      area.scrollLeft = scrollLeft;
    }

    /* 纵向：临时把高度归零，量出真实内容高度，再交给 CSS 的 min / max 夹住。 */
    var style = window.getComputedStyle(area);
    var minHeight = parseFloat(style.minHeight) || 0;
    var border = parseFloat(style.borderBottomWidth) || 0;
    var scrollTop = area.scrollTop;
    var atEnd =
      area.selectionStart === area.value.length &&
      area.selectionEnd === area.value.length;
    var inlineMinHeight = area.style.minHeight;

    area.style.height = "0px";
    area.style.minHeight = "0px";

    var hScroll = area.scrollWidth > area.clientWidth + 1 ? 4 : 0;
    var contentHeight = area.scrollHeight + border + hScroll + 4;
    area.style.minHeight = inlineMinHeight;
    area.style.height = Math.max(minHeight, contentHeight) + "px";

    area.scrollTop = atEnd ? area.scrollHeight : scrollTop;
  }

  function syncWidenTextareas(root) {
    Array.prototype.forEach.call(
      (root || document).querySelectorAll("textarea.ui-textarea--widen"),
      syncWidenTextarea
    );
  }

  document.addEventListener("input", function (event) {
    var area = event.target.closest("textarea.ui-textarea--widen");
    if (area) syncWidenTextarea(area);
  });

  document.addEventListener("focusin", function (event) {
    var area = event.target.closest("textarea.ui-textarea--widen");
    if (area) syncWidenTextarea(area);
  });

  syncWidenTextareas(document);

  if (document.fonts && document.fonts.ready) {
    document.fonts.ready.then(function () {
      syncWidenTextareas(document);
    });
  }

  var widenResizeTimer = null;
  window.addEventListener("resize", function () {
    if (widenResizeTimer) window.clearTimeout(widenResizeTimer);
    widenResizeTimer = window.setTimeout(function () {
      syncWidenTextareas(document);
    }, 120);
  });

  /* ---------------------------------------------------------------- 动效 */
  /* 滚动进入：元素自己写 data-ui-reveal，方向写在值里。 */
  /* 没有 JS 时元素保持可见；这里才加 .ui-reveal 隐藏，再交给观察器。 */

  var reduceMotion = false;
  try {
    reduceMotion = window.matchMedia(
      "(prefers-reduced-motion: reduce)"
    ).matches;
  } catch (error) {
    /* 老浏览器没有 matchMedia 时按正常动效处理 */
  }

  var revealObserver = null;
  if (!reduceMotion && typeof window.IntersectionObserver === "function") {
    revealObserver = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (entry) {
          if (!entry.isIntersecting) return;
          entry.target.classList.add("is-visible");
          revealObserver.unobserve(entry.target);
          playDetails(entry.target);
        });
      },
      { rootMargin: "0px 0px -6% 0px", threshold: 0.1 }
    );
  }

  function reveal(root) {
    var nodes = (root || document).querySelectorAll("[data-ui-reveal]");
    Array.prototype.forEach.call(nodes, function (node) {
      if (node.getAttribute("data-ui-reveal-ready") === "true") return;

      node.setAttribute("data-ui-reveal-ready", "true");
      node.classList.add("ui-reveal");

      var direction = node.getAttribute("data-ui-reveal");
      if (
        direction === "fade" ||
        direction === "left" ||
        direction === "right" ||
        direction === "down"
      ) {
        node.classList.add("ui-reveal--" + direction);
      }

      var delay = node.getAttribute("data-ui-reveal-delay");
      if (delay) {
        node.style.setProperty(
          "--ui-motion-delay",
          /^\d+$/.test(delay) ? delay + "ms" : delay
        );
      }

      if (revealObserver) {
        revealObserver.observe(node);
      } else {
        node.classList.add("is-visible");
        playDetails(node);
      }
    });
  }

  reveal(document);

  /* 点击对话框外的遮罩关闭（ESC 先拦住原生关闭，播完离场再关） */
  document.addEventListener("click", function (event) {
    var dialog = event.target;
    if (!dialog || dialog.tagName !== "DIALOG" || !dialog.open) return;

    var rect = dialog.getBoundingClientRect();
    var outside =
      event.clientX < rect.left ||
      event.clientX > rect.right ||
      event.clientY < rect.top ||
      event.clientY > rect.bottom;

    if (outside) closeDialog(dialog);
  });

  document.addEventListener(
    "cancel",
    function (event) {
      var dialog = event.target;
      if (!dialog || !dialog.classList.contains("ui-dialog")) return;
      event.preventDefault();
      closeDialog(dialog);
    },
    true
  );

  window.UI = Object.assign(window.UI || {}, {
    toast: toast,
    tabs: selectTab,
    reveal: reveal,
    playDetails: playDetails,
    closeDialog: closeDialog,
    syncWidenTextareas: syncWidenTextareas,
  });
})();
