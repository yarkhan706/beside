'use strict';

/* The page's water. The shape of the neck and the spring are the app's own:
   windows/src/fluid.rs and windows/src/motion.rs. Without this script the page is complete, but still. */

const REACH = 1.75; // How far water stretches before it breaks, in sums of the radii.
const THINNEST = 3; // A thinner neck would cross over itself, so there the water parts.
const LONGEST_STEP = 0.05;
const TAU = Math.PI * 2;

const at = (drop, angle) => [drop.x + Math.cos(angle) * drop.r, drop.y + Math.sin(angle) * drop.r];
const circle = ({ x, y, r }) => r < 0.5 ? '' : `M${x - r},${y}a${r},${r} 0 1 1 ${2 * r},0a${r},${r} 0 1 1 ${-2 * r},0Z`;
const distanceOf = (a, b) => Math.hypot(b.x - a.x, b.y - a.y);
const clamp = (value, low, high) => Math.max(low, Math.min(high, value));

function neck(a, b) {
  const distance = distanceOf(a, b);
  const both = a.r + b.r;
  const limit = both * REACH;
  if (Math.min(a.r, b.r) < 0.5 || distance >= limit || distance <= Math.abs(a.r - b.r) + 0.01) return '';
  const crossing = (near, far) => distance < both
    ? Math.acos(clamp((near * near + distance * distance - far * far) / (2 * near * distance), -1, 1)) : 0;
  const crossA = crossing(a.r, b.r);
  const crossB = crossing(b.r, a.r);
  const width = 0.5 * Math.min(1, (limit - distance) / (limit * 0.3));
  const toward = Math.atan2(b.y - a.y, b.x - a.x);
  const tangent = Math.acos((a.r - b.r) / distance);
  const fromA = crossA + (tangent - crossA) * width;
  const fromB = Math.PI - crossB - (Math.PI - crossB - tangent) * width;
  const edge = (side) => {
    const [angleA, angleB] = [toward + side * fromA, toward + side * fromB];
    const [start, end] = [at(a, angleA), at(b, angleB)];
    const pull = Math.min(width * 2.4, Math.hypot(end[0] - start[0], end[1] - start[1]) / both) * Math.min(1, distance * 2 / both);
    const handle = (from, angle, length) => [from[0] + Math.cos(angle) * length, from[1] + Math.sin(angle) * length];
    return [start, handle(start, angleA - side * Math.PI / 2, a.r * pull), handle(end, angleB + side * Math.PI / 2, b.r * pull), end];
  };
  const [top, bottom] = [edge(-1), edge(1)];
  const across = { x: -Math.sin(toward), y: Math.cos(toward) };
  const sideAt = (points, t) => {
    const weights = [(1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3];
    return points.reduce((sum, [x, y], i) => sum + weights[i] * (x * across.x + y * across.y), 0);
  };
  if ([0.2, 0.35, 0.5, 0.65, 0.8].some((t) => sideAt(bottom, t) - sideAt(top, t) < THINNEST)) return '';
  return `M${top[0]}C${top[1]} ${top[2]} ${top[3]}L${bottom[3]}C${bottom[2]} ${bottom[1]} ${bottom[0]}Z`;
}

class Spring {
  constructor(value, pull = 210, brake = 0.62) {
    Object.assign(this, { value, target: value, speed: 0, pull, brake });
  }

  step(seconds) {
    const pace = Math.sqrt(this.pull);
    const swing = pace * Math.sqrt(1 - this.brake * this.brake);
    const [sin, cos] = [Math.sin(swing * seconds), Math.cos(swing * seconds)];
    const calmed = Math.exp(-this.brake * pace * seconds);
    const [from, was] = [this.value - this.target, this.speed];
    this.value = this.target + calmed * (from * cos + (was + this.brake * pace * from) / swing * sin);
    this.speed = calmed * (was * cos - (this.pull * from + this.brake * pace * was) / swing * sin);
  }

  jump(value = this.target) {
    this.value = this.target = value;
    this.speed = 0;
  }
}

function addWater(parent) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('class', 'water');
  svg.setAttribute('aria-hidden', 'true');
  parent.prepend(svg);
  return svg;
}

/* Each part is a path of its own, because parts that overlap in one path can cut holes in each other. */
function paint(water, parts) {
  while (water.children.length < parts.length) {
    water.append(document.createElementNS('http://www.w3.org/2000/svg', 'path'));
  }
  [...water.children].forEach((path, index) => path.setAttribute('d', parts[index] ?? ''));
}

/* One clock for everything that moves. Only what is on screen is drawn. */
const stage = {
  isCalm: matchMedia('(prefers-reduced-motion: reduce)').matches,
  scenes: [],

  add(element, scene) {
    this.scenes.push(scene);
    new IntersectionObserver(([entry]) => {
      const appears = entry.isIntersecting && !scene.isSeen;
      scene.isSeen = entry.isIntersecting;
      if (appears && !this.isCalm) scene.appear?.();
    }, { rootMargin: '80px' }).observe(element);
    new ResizeObserver(() => { scene.measure?.(); scene.rest(); scene.draw(); }).observe(element);
  },

  setCalm(isCalm) {
    this.isCalm = isCalm;
    document.body.classList.toggle('calm', isCalm);
    if (isCalm) for (const scene of this.scenes) this.settle(scene);
  },

  settle(scene) {
    scene.rest();
    scene.draw();
  },

  run() {
    let last = performance.now();
    const tick = (now) => {
      const seconds = clamp((now - last) / 1000, 0, LONGEST_STEP);
      last = now;
      if (!this.isCalm) {
        for (const scene of this.scenes) {
          if (!scene.isSeen) continue;
          scene.step(seconds);
          scene.draw();
        }
      }
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  },
};

/* The phone and the PC. They float, lean to the pointer, and pass smaller drops to each other. */
function hero() {
  const drops = document.getElementById('drops');
  const water = addWater(drops);
  const FLOAT = 5;
  const TRIP = 2.3;
  const REST = 1.3;

  const makeDrop = (element, phase) => ({ element, phase, x: new Spring(0), y: new Spring(0), size: new Spring(1, 260, 0.3), home: null });
  const phone = makeDrop(drops.querySelector('.phone'), 0);
  const pc = makeDrop(drops.querySelector('.pc'), 2);
  const both = [phone, pc];
  let time = 0;
  let trip = -1.6; // Seconds into the small drop's way. Below zero it waits.
  let isReturning = false;
  let held = null;
  let isMet = false;
  let apart = 0; // Seconds left of standing apart when the page opens.

  const placeOf = (drop) => ({
    x: drop.home.x + drop.x.value, y: drop.home.y + drop.y.value, r: drop.home.r * drop.size.value,
  });

  function traveller(a, b) {
    if (trip <= 0) return null;
    const [from, to] = isReturning ? [b, a] : [a, b];
    const way = trip / TRIP;
    const t = way * way * (3 - 2 * way);
    // Around the outside, over the hollow between the two.
    const OUT = 1.2;
    const bend = { x: (a.x + b.x) / 2 + (b.y - a.y) * OUT, y: (a.y + b.y) / 2 - (b.x - a.x) * OUT };
    const mix = (axis) => (1 - t) ** 2 * from[axis] + 2 * t * (1 - t) * bend[axis] + t * t * to[axis];
    return { x: mix('x'), y: mix('y'), r: a.r * 0.17 };
  }

  const scene = {
    measure() {
      for (const drop of both) {
        const r = drop.element.offsetWidth / 2;
        drop.home = { x: drop.element.offsetLeft + r, y: drop.element.offsetTop + r, r };
      }
    },
    /* Once, when the page opens: they start apart and find each other. */
    appear() {
      if (isMet || location.hash) return;
      isMet = true;
      apart = 0.7;
      this.measure();
      const distance = distanceOf(phone.home, pc.home);
      const far = (phone.home.r + pc.home.r) * (REACH - 0.35) - distance;
      // On a narrow page there is text above the phone, so there the PC comes to it.
      const isNarrow = !matchMedia('(min-width: 62rem)').matches;
      const [mover, side] = isNarrow ? [pc, 1] : [phone, -1];
      mover.x.value = side * far * (pc.home.x - phone.home.x) / distance;
      mover.y.value = side * far * (pc.home.y - phone.home.y) / distance;
    },
    step(seconds) {
      if ((apart -= seconds) > 0) return;
      time += seconds;
      for (const drop of both) {
        if (drop !== held?.drop) {
          drop.x.target = Math.sin(time * 0.9 + drop.phase) * FLOAT + lean.x * drop.home.r * 0.09;
          drop.y.target = Math.cos(time * 0.7 + drop.phase) * FLOAT + lean.y * drop.home.r * 0.09;
          drop.x.step(seconds);
          drop.y.step(seconds);
        }
        drop.size.step(seconds);
      }
      if (held) return;
      trip += seconds;
      if (trip < TRIP) return;
      (isReturning ? phone : pc).size.speed += 0.5;
      isReturning = !isReturning;
      trip = -REST;
    },
    rest() {
      for (const drop of both) [drop.x, drop.y].forEach((axis) => axis.jump(0));
      for (const drop of both) drop.size.jump(1);
      trip = -REST;
    },
    draw() {
      const [a, b] = both.map(placeOf);
      const small = traveller(a, b);
      paint(water, [circle(a), circle(b), neck(a, b), ...(small ? [circle(small), neck(small, a), neck(small, b)] : [])]);
      for (const drop of both) drop.element.style.transform = `translate(${drop.x.value}px, ${drop.y.value}px)`;
    },
  };

  const lean = { x: 0, y: 0 };
  addEventListener('pointermove', (event) => {
    if (event.pointerType !== 'mouse' || !scene.isSeen) return;
    const box = drops.getBoundingClientRect();
    lean.x = clamp((event.clientX - box.left - box.width / 2) / innerWidth * 2, -1, 1);
    lean.y = clamp((event.clientY - box.top - box.height / 2) / innerHeight * 2, -1, 1);
  });
  phone.element.addEventListener('pointerdown', (event) => {
    if (event.button !== 0 || event.pointerType !== 'mouse' || event.target.closest('a') || stage.isCalm) return;
    held = { drop: phone, x: event.clientX - phone.x.value, y: event.clientY - phone.y.value };
    trip = -REST;
    phone.element.setPointerCapture(event.pointerId);
    phone.element.classList.add('held');
  });
  phone.element.addEventListener('pointermove', (event) => {
    if (!held) return;
    phone.x.jump(event.clientX - held.x);
    phone.y.jump(event.clientY - held.y);
  });
  phone.element.addEventListener('lostpointercapture', () => {
    held = null;
    phone.element.classList.remove('held');
  });

  drops.classList.add('flows');
  scene.measure();
  stage.add(drops, scene);
}

/* A scene that only needs its box and a clock. */
function toy(id, make) {
  const box = document.getElementById(id);
  const water = addWater(box);
  const size = { width: 1, height: 1 };
  const scene = {
    measure() { Object.assign(size, { width: water.clientWidth, height: water.clientHeight }); },
    ...make(box, water, size),
  };
  scene.measure();
  stage.add(box, scene);
}

/* The app that is open is marked by a drop, as on the app's own tabs: a quick head and a slower tail. */
function apps() {
  const TURN = 1.7;
  const ORDER = [0, 5, 2, 7, 4, 1, 6, 3];
  toy('apps', (box, water) => {
    const icons = [...box.querySelectorAll('i')];
    const head = { x: new Spring(0, 170, 0.75), y: new Spring(0, 170, 0.75) };
    const tail = { x: new Spring(0, 60, 0.85), y: new Spring(0, 60, 0.85) };
    let turn = 0;
    let waited = 0;
    function aim() {
      const icon = icons[ORDER[turn]];
      const place = { x: icon.offsetLeft + icon.offsetWidth / 2, y: icon.offsetTop + icon.offsetHeight / 2 };
      for (const part of [head, tail]) for (const axis of ['x', 'y']) part[axis].target = place[axis];
      icons.forEach((other) => other.classList.toggle('on', other === icon));
    }
    return {
      step(seconds) {
        waited += seconds;
        if (waited > TURN) [waited, turn] = [0, (turn + 1) % ORDER.length];
        aim();
        for (const part of [head, tail]) for (const axis of ['x', 'y']) part[axis].step(seconds);
      },
      rest() {
        aim();
        for (const part of [head, tail]) for (const axis of ['x', 'y']) part[axis].jump();
      },
      draw() {
        const radius = icons[0].offsetWidth / 2;
        const a = { x: head.x.value, y: head.y.value, r: radius };
        const b = { x: tail.x.value, y: tail.y.value, r: radius };
        b.r *= 1 - 0.45 * Math.min(1, distanceOf(a, b) / (radius * 3));
        paint(water, [circle(a), circle(b), neck(a, b)]);
      },
    };
  });
}

/* A drop carries the text from one device to the other, and then back. */
function copy() {
  const TRIP = 1.1;
  const REST = 1.5;
  toy('copy', (box, water, size) => {
    const slips = [...box.querySelectorAll('.slip')];
    let time = 0;
    let isBack = false;
    const show = () => slips.forEach((slip, index) => slip.classList.toggle('empty', time < TRIP && index === (isBack ? 0 : 1)));
    return {
      step(seconds) {
        time += seconds;
        if (time > TRIP + REST) [time, isBack] = [0, !isBack];
        show();
      },
      rest() {
        time = TRIP;
        show();
      },
      draw() {
        const [phone, pc] = slips.map((slip, index) => ({
          x: size.width / 2,
          y: index ? slip.offsetTop - 6 : slip.offsetTop + slip.offsetHeight + 6,
          r: index ? 24 : 16,
        }));
        const way = clamp(time / TRIP, 0, 1);
        const t = way * way * (3 - 2 * way);
        const [from, to] = isBack ? [pc, phone] : [phone, pc];
        const small = { x: phone.x, y: from.y + (to.y - from.y) * t, r: 11 };
        paint(water, [circle(phone), circle(pc), circle(small), neck(phone, small), neck(small, pc)]);
      },
    };
  });
}

/* New ones land on top and push the others down. */
function notes() {
  const TURN = 2.4;
  const box = document.getElementById('notes');
  const cards = [...box.children];
  let turn = 1;
  let waited = 0;
  const place = () => cards.forEach((card, index) => {
    const row = (turn + cards.length - index) % cards.length - 1;
    card.classList.toggle('waiting', row < 0);
    card.style.setProperty('--row', row);
  });
  place();
  box.classList.add('live');
  stage.add(box, {
    step(seconds) {
      waited += seconds;
      if (waited < TURN) return;
      waited = 0;
      turn += 1;
      place();
    },
    rest() {},
    draw() {},
  });
}

/* The tile fills with water as the file arrives. */
function files() {
  const FILL = 5.5;
  const FULL = 1.4;
  const DRAIN = 1.2;
  toy('files', (box, water, size) => {
    const amount = box.querySelector('.amount');
    let time = 0;
    const levelNow = () => {
      if (time < FILL) return 1 - (1 - time / FILL) ** 1.6;
      return time < FILL + FULL ? 1 : 1 - (time - FILL - FULL) / DRAIN;
    };
    return {
      step(seconds) { time = (time + seconds) % (FILL + FULL + DRAIN); },
      rest() { time = FILL * 0.42; },
      draw() {
        const level = levelNow();
        const y = size.height * (1.04 - level * 1.12);
        const swell = 9 * Math.min(1, level * 4);
        let line = `M0,${size.height + 1}`;
        for (let i = 0; i <= 40; i++) {
          const x = i / 40;
          line += `L${x * size.width},${y + Math.sin(x * 7 + time * 2.6) * swell + Math.sin(x * 12 - time * 1.9) * swell * 0.45}`;
        }
        paint(water, [`${line}L${size.width},${size.height + 1}Z`]);
        amount.textContent = `${Math.round(clamp(level, 0, 1) * 100)}%`;
      },
    };
  });
}

/* A row of drops that joins and parts with the sound. */
function sound() {
  const COUNT = 8;
  toy('sound', (_box, water, size) => {
    let time = 0;
    return {
      step(seconds) { time += seconds; },
      rest() { time = 1; },
      draw() {
        const gap = size.width / COUNT;
        const drops = Array.from({ length: COUNT }, (_, i) => {
          const beat = Math.sin(time * 5.2 + i * 1.9) * Math.sin(time * 2.1 + i * 0.7);
          return {
            x: gap * (i + 0.5),
            y: size.height / 2 + Math.sin(time * 2.4 + i * 0.8) * size.height * 0.24,
            r: gap * (0.34 + 0.13 * beat),
          };
        });
        paint(water, [...drops.map(circle), ...drops.slice(1).map((drop, i) => neck(drops[i], drop))]);
      },
    };
  });
}

/* Tiles beside each other reach over the gap and join: some by turns, and those near the pointer. */
function bridges() {
  const HALF = 46;
  const WAIST = 0.42;
  const NEAR = 210;
  const TURN = 0.7;
  const box = document.querySelector('.bento');
  const tiles = [...box.querySelectorAll('.tile:not(.ink, .files)')];
  const water = addWater(box);
  water.classList.add('joints');
  let joints = [];
  let time = 0;
  let pointer = null;

  const boxOf = (tile) => ({ left: tile.offsetLeft, top: tile.offsetTop, right: tile.offsetLeft + tile.offsetWidth, bottom: tile.offsetTop + tile.offsetHeight });
  function jointOf(a, b, gap) {
    const between = (low, high) => ({ middle: (low + high) / 2, room: high - low });
    const isBeside = (end, start) => start - end > 0 && start - end < gap * 1.5;
    if (isBeside(a.right, b.left)) return { isAcross: true, from: a.right, to: b.left, ...between(Math.max(a.top, b.top), Math.min(a.bottom, b.bottom)) };
    if (isBeside(a.bottom, b.top)) return { isAcross: false, from: a.bottom, to: b.top, ...between(Math.max(a.left, b.left), Math.min(a.right, b.right)) };
    return null;
  }
  function shape({ isAcross, from, to, middle, open }) {
    const half = HALF * Math.max(0, open.value);
    if (half < 1) return '';
    const point = (along, side) => isAcross ? `${along},${middle + side}` : `${middle + side},${along}`;
    const [start, end, center] = [from - 3, to + 3, (from + to) / 2];
    const waist = half * WAIST;
    const edge = (first, last, side) => `C${point(first + (center - first) * 0.35, side * waist * 1.15)} ${point(first + (center - first) * 0.6, side * waist)} ${point(center, side * waist)}`
      + `C${point(last + (center - last) * 0.6, side * waist)} ${point(last + (center - last) * 0.35, side * waist * 1.15)} ${point(last, side * half)}`;
    return `M${point(start, -half)}${edge(start, end, -1)}L${point(end, half)}${edge(end, start, 1)}Z`;
  }

  box.addEventListener('pointermove', (event) => {
    const { left, top } = box.getBoundingClientRect();
    pointer = event.pointerType === 'mouse' ? { x: event.clientX - left, y: event.clientY - top } : null;
  });
  box.addEventListener('pointerleave', () => { pointer = null; });

  stage.add(box, {
    measure() {
      const gap = parseFloat(getComputedStyle(box).columnGap);
      const boxes = tiles.map(boxOf);
      joints = boxes.flatMap((a) => boxes.map((b) => jointOf(a, b, gap)))
        .filter((joint) => joint && joint.room > HALF * 3)
        .map((joint) => ({ ...joint, open: new Spring(0, 90, 0.42) }));
    },
    step(seconds) {
      time += seconds;
      const turn = Math.floor(time / TURN);
      joints.forEach((joint, index) => {
        const isTurn = (index * 5 + turn) % joints.length < Math.ceil(joints.length / 2.5);
        const center = (joint.from + joint.to) / 2;
        const place = joint.isAcross ? { x: center, y: joint.middle } : { x: joint.middle, y: center };
        joint.open.target = isTurn || (pointer && distanceOf(place, pointer) < NEAR) ? 1 : 0;
        joint.open.step(seconds);
      });
    },
    rest() { joints.forEach(({ open }) => open.jump(1)); },
    draw() { paint(water, joints.map(shape)); },
  });
}

/* A tile wobbles like jelly when the pointer enters it. */
function jelly() {
  const PUSH = 95;
  for (const tile of document.querySelectorAll('.tile')) {
    const wide = new Spring(0, 260, 0.2);
    const isMoving = () => Math.abs(wide.value) > 0.05 || Math.abs(wide.speed) > 1;
    tile.addEventListener('pointerenter', (event) => {
      if (event.pointerType === 'mouse' && !stage.isCalm) wide.speed += PUSH;
    });
    stage.add(tile, {
      step(seconds) { if (isMoving()) wide.step(seconds); else wide.jump(0); },
      rest() { wide.jump(0); },
      draw() {
        tile.style.transform = wide.value ? `scale(${1 + wide.value / tile.offsetWidth * 2}, ${1 - wide.value / tile.offsetHeight * 2})` : '';
      },
    });
  }
}

/* A drop runs down the steps with the reader and fills each number it passes. */
function steps() {
  const RADIUS = 24;
  const list = document.getElementById('steps');
  const items = [...list.children];
  const water = addWater(list);
  const runner = new Spring(RADIUS, 120, 0.75);
  const levels = items.map(() => new Spring(0, 200, 0.5));
  const placeOf = (index) => items[index].offsetTop + RADIUS;

  function aim() {
    const line = innerHeight * 0.6 - list.getBoundingClientRect().top;
    runner.target = clamp(line, placeOf(0), placeOf(items.length - 1));
  }
  function fill() {
    items.forEach((item, index) => {
      const isReached = runner.value >= placeOf(index) - RADIUS;
      levels[index].target = isReached ? 1 : 0;
      item.classList.toggle('reached', isReached);
    });
  }
  stage.add(list, {
    step(seconds) {
      aim();
      runner.step(seconds);
      fill();
      levels.forEach((level) => level.step(seconds));
    },
    rest() {
      runner.jump(placeOf(items.length - 1));
      fill();
      levels.forEach((level) => level.jump());
    },
    draw() {
      const drop = { x: RADIUS, y: runner.value, r: 11 };
      const filled = items.map((_, index) => ({ x: RADIUS, y: placeOf(index), r: RADIUS * Math.max(0, levels[index].value) }));
      paint(water, [circle(drop), ...filled.flatMap((number) => [circle(number), neck(drop, number)])]);
    },
  });
}

/* The surface of the pool. A drop falls in when it comes into view, and the pointer stirs it. */
function pool() {
  const COUNT = 90;
  const FALL = 1500;
  const DEEP = 40; // Room under the resting surface, so that a trough shows no gap.
  const box = document.querySelector('.pool');
  const water = addWater(box);
  const heights = new Float32Array(COUNT);
  const speeds = new Float32Array(COUNT);
  let size = { width: 1, height: 1 };
  let time = 0;
  let falling = null;

  const columnAt = (x) => clamp(Math.round(x / size.width * (COUNT - 1)), 0, COUNT - 1);
  function push(x, force) {
    const middle = columnAt(x);
    const reach = clamp(Math.round(70 / size.width * COUNT), 3, 16);
    for (let i = Math.max(0, middle - reach); i <= Math.min(COUNT - 1, middle + reach); i++) {
      speeds[i] += force * (1 + Math.cos((i - middle) / reach * Math.PI)) / 2;
    }
  }
  const surface = (i) => size.height - DEEP - clamp(heights[i], -DEEP + 6, 80) - Math.sin(i / COUNT * TAU * 1.5 + time) * 4;

  function ripple(seconds) {
    const STEPS = 3;
    const part = seconds / STEPS;
    for (let round = 0; round < STEPS; round++) {
      for (let i = 0; i < COUNT; i++) {
        const before = heights[Math.max(0, i - 1)];
        const after = heights[Math.min(COUNT - 1, i + 1)];
        speeds[i] += ((before + after - 2 * heights[i]) * 900 - heights[i] * 14 - speeds[i] * 1.5) * part;
      }
      for (let i = 0; i < COUNT; i++) heights[i] += speeds[i] * part;
    }
  }

  stage.add(box, {
    measure() { size = { width: box.offsetWidth, height: water.clientHeight }; },
    appear() { falling = { x: size.width * 0.68, y: -160, r: 20, speed: 0, wait: 0.5 }; },
    step(seconds) {
      time += seconds * 0.8;
      if (falling && (falling.wait -= seconds) < 0) {
        falling.speed += FALL * seconds;
        falling.y += falling.speed * seconds;
        if (falling.y > surface(columnAt(falling.x)) + falling.r) {
          push(falling.x, -520);
          falling = null;
        }
      }
      ripple(seconds);
    },
    rest() {
      heights.fill(0);
      speeds.fill(0);
      falling = null;
    },
    draw() {
      let line = `M0,${size.height + 2}`;
      for (let i = 0; i < COUNT; i++) line += `L${i / (COUNT - 1) * size.width},${surface(i)}`;
      paint(water, [`${line}L${size.width},${size.height + 2}Z`, falling && falling.wait < 0 ? circle(falling) : '']);
    },
  });

  box.addEventListener('pointermove', (event) => {
    const isNear = event.clientY - box.getBoundingClientRect().top < 160;
    if (!stage.isCalm && isNear) push(event.clientX, clamp(event.movementX, -30, 30) * 1.6);
  });
}

function motionButton() {
  const button = document.getElementById('motion');
  const label = () => { button.textContent = stage.isCalm ? 'Play motion' : 'Pause motion'; };
  button.addEventListener('click', () => {
    stage.setCalm(!stage.isCalm);
    label();
  });
  button.hidden = false;
  label();
}

bridges();
hero();
apps();
copy();
notes();
files();
sound();
steps();
pool();
jelly();
motionButton();
stage.setCalm(stage.isCalm);
stage.run();
