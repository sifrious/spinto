// spinto.dev: clips play only while on screen, docs pages get an "On this page" list,
// and svg.dg diagrams start when they scroll into view. No dependencies.
(function () {
  'use strict';

  var reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  var dark = window.matchMedia('(prefers-color-scheme: dark)');
  var observe = 'IntersectionObserver' in window;

  // Clips: <figure data-clip="name" data-speed="×4"> holding a <video>, on the tour and the home page.
  // A small script in the page's <head> takes autoplay off each video as it's parsed, so no clip
  // loads before it's on screen. Here, a clip plays while any part of it is on screen.

  var videos = Array.prototype.slice.call(document.querySelectorAll('figure[data-clip] video'));

  var narrow = window.matchMedia('(max-width: 640px)');

  // A clip has up to four recordings: light and dark, each in a desktop and a phone cut. The
  // matching <source media> picks the video; this picks the poster to match.
  function setPosters() {
    videos.forEach(function (video) {
      var d = video.dataset;
      if (!d.posterDark && !d.posterM) return;
      if (!d.posterLight) d.posterLight = video.getAttribute('poster');
      var poster = d.posterLight;
      if (narrow.matches && dark.matches && d.posterMDark) poster = d.posterMDark;
      else if (narrow.matches && d.posterM) poster = d.posterM;
      else if (dark.matches && d.posterDark) poster = d.posterDark;
      video.poster = poster;
    });
  }

  function realtime(src) {
    var file = src.split('/').pop();
    if (/-m(-dark)?\.mp4$/.test(file)) return true;
    if (['wait-resume.mp4', 'waiting-list.mp4', 'phone-dark.mp4'].indexOf(file) > -1) return true;
    return /-dark\.mp4$/.test(file) && ['run-live-dark.mp4', 'wait-resume-dark.mp4', 'waiting-list-dark.mp4'].indexOf(file) < 0;
  }

  function play(video) {
    var started = video.play();
    if (started && started.catch) started.catch(function () {});
  }

  videos.forEach(function (video) {
    var figure = video.closest('figure');
    var media = video.parentElement;

    if (figure.dataset.speed) {
      var badge = document.createElement('span');
      badge.className = 'speed';
      var words = document.createElement('span');
      words.className = 'sr';
      words.textContent = 'Sped up ';
      badge.append(words, figure.dataset.speed);
      media.append(badge);
      // The phone and dark cuts recorded later play in real time; only the original clips are sped up.
      var sync = function () { if (video.currentSrc) badge.hidden = realtime(video.currentSrc); };
      ['loadstart', 'loadedmetadata'].forEach(function (name) { video.addEventListener(name, sync); });
      sync();
    }

    if (!observe && !reduce) {
      // No IntersectionObserver: play the way the markup asks.
      video.autoplay = true;
      play(video);
      return;
    }

    video.autoplay = false;
    video.removeAttribute('autoplay');
    video.pause();

    if (reduce) {
      var title = figure.querySelector('.title');
      var button = document.createElement('button');
      button.type = 'button';
      button.className = 'play';
      var name = document.createElement('span');
      name.className = 'sr';
      name.textContent = title ? ': ' + title.textContent : '';
      button.append('Play', name);
      button.addEventListener('click', function () {
        video.controls = true;
        button.remove();
        play(video);
      });
      media.append(button);
    }
  });

  setPosters();
  if (dark.addEventListener) { dark.addEventListener('change', setPosters); narrow.addEventListener('change', setPosters); }

  if (observe && !reduce && videos.length) {
    var clipWatcher = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (entry.isIntersecting) play(entry.target);
        else entry.target.pause();
      });
    }, { threshold: 0 });
    videos.forEach(function (video) { clipWatcher.observe(video); });
  }

  // Docs: "On this page", built from the page's h2 headings.

  var toc = document.querySelector('.toc');
  var body = document.querySelector('.doc-body');

  if (toc && body) {
    var headings = Array.prototype.slice.call(body.querySelectorAll('h2'));
    var list = toc.querySelector('ul');
    var links = [];

    headings.forEach(function (heading) {
      // Link to the doc's own <a name> anchor when the heading has one, so the URL matches its contents list.
      var before = heading.previousElementSibling;
      var anchor = before && before.matches('p') ? before.querySelector('a[name]:only-child:empty') : null;
      var id = anchor ? anchor.getAttribute('name') : heading.id;
      if (!id) return;

      var item = document.createElement('li');
      var link = document.createElement('a');
      link.href = '#' + id;
      link.textContent = heading.textContent;
      item.append(link);
      list.append(item);
      links.push({ heading: heading, link: link });
    });

    if (links.length) {
      toc.hidden = false;
      document.documentElement.classList.add('has-toc');

      // The doc's own contents list, before the first h2, is hidden where the sidebar list shows.
      var first = headings[0];
      Array.prototype.some.call(body.children, function (child) {
        if (child === first || child.contains(first)) return true;
        if (child.matches('ul') && child.querySelectorAll('a').length &&
            Array.prototype.every.call(child.querySelectorAll('a'), function (a) { return a.getAttribute('href').charAt(0) === '#'; })) {
          child.classList.add('doc-toc');
          return true;
        }
        return false;
      });

      if (observe) {
        var current = null;
        var visible = new Set();
        var mark = function () {
          var top = links.filter(function (l) { return visible.has(l.heading); })[0];
          if (!top) return;
          if (current) current.classList.remove('is-current');
          current = top.link;
          current.classList.add('is-current');
        };
        var headingWatcher = new IntersectionObserver(function (entries) {
          entries.forEach(function (entry) {
            if (entry.isIntersecting) visible.add(entry.target);
            else visible.delete(entry.target);
          });
          mark();
        }, { rootMargin: '0px 0px -65% 0px' });
        links.forEach(function (l) { headingWatcher.observe(l.heading); });
      }
    }
  }

  // Docs sidebar: a disclosure on narrow screens, always open on wide ones.

  var menu = document.querySelector('.docs-nav details');
  if (menu) {
    var wide = window.matchMedia('(min-width: 960px)');
    var fit = function () { menu.open = wide.matches; };
    fit();
    if (wide.addEventListener) wide.addEventListener('change', fit);
  }

  // Diagrams: svg.dg gets is-armed up front and is-in each time it scrolls into view,
  // and its SMIL animations restart from 0. Under reduced motion they stay paused.

  var diagrams = Array.prototype.slice.call(document.querySelectorAll('svg.dg'));

  if (reduce) {
    diagrams.forEach(function (svg) { if (svg.pauseAnimations) svg.pauseAnimations(); });
  } else if (observe && diagrams.length) {
    var diagramWatcher = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        var svg = entry.target;
        if (entry.isIntersecting) {
          svg.classList.add('is-in');
          if (svg.setCurrentTime) svg.setCurrentTime(0);
          if (svg.unpauseAnimations) svg.unpauseAnimations();
        } else {
          svg.classList.remove('is-in');
        }
      });
    }, { threshold: 0.3 });
    diagrams.forEach(function (svg) {
      svg.classList.add('is-armed');
      diagramWatcher.observe(svg);
    });
  }
})();
