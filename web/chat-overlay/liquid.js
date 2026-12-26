// Liquid: one surface under the real messages. It reads where each one is, whatever moves it, so every way in, out and font still works.
const goo = (() => {
  const cv = $('goo'),
    MAX = 28,
    live = new Map();
  let gl,
    u = {},
    drops = [],
    running = false,
    last = 0,
    until = 0,
    still = 0,
    draws = 0,
    was = '';
  const SRC = `#version 300 es
precision highp float; out vec4 o; uniform float K,Y,M; uniform vec4 B[${MAX}],C[${MAX}],D[${MAX}],G[${MAX}]; uniform int N;
float box(vec2 p,vec4 b,float r,float t){ p-=b.xy; float s=sin(t),c=cos(t); p=vec2(c*p.x+s*p.y,c*p.y-s*p.x); vec2 h=b.zw*.5, q=abs(p)-h+r; return length(max(q,0.))+min(max(q.x,q.y),0.)-r; }
float field(vec2 p,out vec4 col,out vec4 edge){ float s=0.,w=0.; vec4 c=vec4(0),e=vec4(0); for(int i=0;i<N;i++){ float d=box(p,B[i],min(C[i].w,min(B[i].z,B[i].w)*.5),D[i].x); s+=exp(-d/M); float m=exp(-d/13.); c+=vec4(C[i].rgb,D[i].y)*m; e+=vec4(G[i].rgb,D[i].z)*m; w+=m; } col=c/max(w,1e-9); edge=e/max(w,1e-9); return -M*log(max(s,1e-9)); }
void main(){ vec2 p=vec2(gl_FragCoord.x,Y-gl_FragCoord.y)/K; vec4 c,g,x,y; float d=field(p,c,g), a=smoothstep(.5,-.5,d*K); vec3 rgb=vec3(0);
 if(a>0.){ vec2 n=vec2(field(p+vec2(1,0),x,y)-d,field(p+vec2(0,1),x,y)-d); float rim=smoothstep(-15.,0.,d), up=-n.y; rgb=c.rgb*c.rgb*(1.+rim*rim*(.20*max(up,0.)-.20*max(-up,0.)))+pow(rim,9.)*max(up,0.)*.22; rgb=sqrt(max(rgb,0.)); }
 vec4 o1=vec4(rgb,1)*a*c.a; float ink=max(0.,-g.a), glow=max(0.,g.a);
 if(ink>0.){ float r=smoothstep(4.*ink+.5,4.*ink-.5,d)*min(1.,ink*3.)*c.a; o1+=vec4(g.rgb,1)*r*(1.-a); }
 if(glow>0.){ float r=exp(-max(d,0.)/(9.*glow+3.))*min(1.,.35+.5*glow)*c.a; o1+=vec4(g.rgb,1)*r*(1.-a); }
 o=o1; }`;
  // The graphics driver can take the surface away (a reset, a crash): plain bubbles until it is back.
  cv.addEventListener('webglcontextlost', e => {
    e.preventDefault();
    gl = null;
    goo.wake();
  });
  cv.addEventListener('webglcontextrestored', () => {
    gl = undefined;
    was = '';
    goo.wake();
  });
  function start() {
    if (gl !== undefined) return !!gl;
    gl = cv.getContext('webgl2', { premultipliedAlpha: true, antialias: false });
    if (!gl) return false;
    const p = gl.createProgram();
    for (const [k, s] of [
      [gl.VERTEX_SHADER, '#version 300 es\nin vec2 a; void main(){ gl_Position=vec4(a,0,1); }'],
      [gl.FRAGMENT_SHADER, SRC],
    ]) {
      const x = gl.createShader(k);
      gl.shaderSource(x, s);
      gl.compileShader(x);
      if (!gl.getShaderParameter(x, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(x));
      gl.attachShader(p, x);
    }
    gl.bindAttribLocation(p, 0, 'a');
    gl.linkProgram(p);
    gl.useProgram(p);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    for (const n of ['K', 'Y', 'M', 'B', 'C', 'D', 'G', 'N']) u[n] = gl.getUniformLocation(p, n);
    return true;
  }
  const rgb = s =>
      s
        .trim()
        .split(/\s+/)
        .map(n => n / 255),
    hex = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) / 255),
    num = (s, i = 0) => (s === 'none' ? NaN : parseFloat(s.split(' ')[i]));
  // Where a message is on the picture right now: size, turn, how much of it is open, how solid.
  function read(d, s) {
    const c = getComputedStyle(d),
      r = d.getBoundingClientRect(),
      sx = num(c.scale),
      sy = num(c.scale, 1),
      m = c.transform === 'none' ? null : new DOMMatrix(c.transform);
    let w = d.offsetWidth * (isNaN(sx) ? 1 : sx),
      h = d.offsetHeight * (isNaN(sx) ? 1 : isNaN(sy) ? sx : sy),
      t = ((num(c.rotate) || 0) * Math.PI) / 180,
      x = (r.left + r.width / 2 - s.left) / k,
      y = (r.top + r.height / 2 - s.top) / k;
    if (m) {
      if (m.is2D) {
        w *= Math.hypot(m.a, m.b);
        h *= Math.hypot(m.c, m.d);
        t += Math.atan2(m.b, m.a);
      } else h = r.height / k;
    }
    // Opening or closing from the right: "inset(<top> <right> …", the right one a share of its width.
    const cut = Math.min(1, /^inset\(\S+ (?:calc\()?([\d.]+)%/.exec(c.clipPath)?.[1] / 100 || 0);
    if (cut > 0) {
      x -= (w * cut) / 2;
      w *= 1 - cut;
    }
    const a = +c.opacity,
      dim = d.classList.contains('dim'),
      sink = dim ? 0 : (1 - a) * Math.min(w, h),
      fx = /\bfx-(\w+)/.exec(d.className)?.[1],
      gc = /glow|line|pop/.test(fx) ? c.getPropertyValue('--gc').trim() : '',
      gp = +c.getPropertyValue('--gp') || 1,
      pc = c.getPropertyValue('--pc').trim(),
      nc = c.getPropertyValue('--nc').trim();
    return {
      b: [x, y, Math.max(0, w - sink), Math.max(0, h - sink)],
      c: rgb(c.getPropertyValue('--bgc')),
      r: +c.getPropertyValue('--r'),
      t,
      a: +c.getPropertyValue('--op') * (dim ? a : Math.min(1, a * 2)),
      e: fx === 'glow' ? gp : fx === 'soft' ? gp * 1.1 : fx === 'pop' ? -gp : fx === 'line' ? -gp * 0.7 : 0,
      g: fx === 'soft' ? [0, 0, 0] : gc.startsWith('#') ? hex(gc) : hex(gc.includes('nc') ? nc : pc),
    };
  }
  function collect() {
    const s = stage.getBoundingClientRect(),
      out = new Map();
    for (const d of chat.children) if (!d.hidden && !d.classList.contains('mute')) out.set(d, read(d, s));
    for (const h of heads.children) {
      const f = h.firstChild,
        r = f.getBoundingClientRect(),
        c = getComputedStyle(f).backgroundColor.match(/[\d.]+/g);
      if (r.width)
        out.set(h, {
          b: [
            (r.left + r.width / 2 - s.left) / k,
            (r.top + r.height / 2 - s.top) / k,
            r.width / k,
            r.height / k,
          ],
          c: c.slice(0, 3).map(n => n / 255),
          r: 999,
          t: 0,
          a: +getComputedStyle(h).opacity,
          e: 0,
          g: [0, 0, 0],
        });
    }
    return out;
  }
  function tick(now) {
    if (!liquid() || !gl) {
      running = false;
      return;
    }
    const dt = Math.min(0.034, (now - last) / 1000),
      f = 1 - Math.exp(-dt / 0.03);
    last = now;
    const to = collect();
    for (const [d, x] of to) {
      let v = live.get(d);
      if (!v) {
        v = { b: [x.b[0], x.b[1], 0, 0], c: x.c, g: x.g, r: x.r, t: x.t, a: x.a, e: x.e };
        live.set(d, v);
      }
      const mix = (a, b) => (Math.abs(b - a) < 0.0015 ? b : a + (b - a) * f);
      v.b = v.b.map((n, i) => mix(n, x.b[i]));
      v.c = v.c.map((n, i) => mix(n, x.c[i]));
      v.g = v.g.map((n, i) => mix(n, x.g[i]));
      for (const q of ['r', 't', 'a', 'e']) v[q] = mix(v[q], x[q]);
    }
    for (const [d, v] of live)
      if (!to.has(d)) {
        v.b[2] *= 1 - f * 0.7;
        v.b[3] *= 1 - f * 0.7;
        if (v.b[2] < 3 || v.b[3] < 3) live.delete(d);
      }
    drops = drops.filter(d => {
      d.w -= dt;
      if (d.w > 0) return true;
      d.vy += 1500 * dt;
      d.x += d.vx * dt;
      d.y += d.vy * dt;
      const h = live.get(d.of);
      return d.y < 1100 && !(d.vy > 0 && h && d.y > h.b[1]);
    });
    const key = paint();
    still = key === was && !drops.length ? still + 1 : 0;
    was = key;
    if (still > 8 && now > until) running = false;
    else requestAnimationFrame(tick);
  }
  function paint() {
    const P = [...live.values()]
        .map(v => ({ ...v, w: 0 }))
        .concat(
          drops
            .filter(d => d.w <= 0)
            .map(d => ({ b: [d.x, d.y, d.r * 2, d.r * 2], c: d.c, r: d.r, t: 0, a: 1, e: 0, g: [0, 0, 0] })),
        )
        .filter(v => v.b[2] > 1 && v.b[3] > 1)
        .slice(0, MAX),
      key = JSON.stringify([
        P.map(v => [...v.b, ...v.c, ...v.g, v.r, v.t, v.a, v.e].map(n => Math.round(n * 200))),
        S.melt,
        cv.width,
      ]);
    if (key === was) return key;
    const K = cv.width / 1920;
    gl.viewport(0, 0, cv.width, cv.height);
    gl.disable(gl.SCISSOR_TEST);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    draws++;
    if (!P.length) return key;
    // Only the part of the picture that has liquid in it is worked out.
    const m = P.some(v => v.e > 0) ? 90 : 30,
      half = v => Math.hypot(v.b[2], v.t ? v.b[3] : 0) / 2,
      tall = v => (v.t ? Math.hypot(v.b[2], v.b[3]) / 2 : v.b[3] / 2),
      x0 = Math.min(...P.map(v => v.b[0] - half(v))) - m,
      x1 = Math.max(...P.map(v => v.b[0] + half(v))) + m,
      y0 = Math.min(...P.map(v => v.b[1] - tall(v))) - m,
      y1 = Math.max(...P.map(v => v.b[1] + tall(v))) + m;
    gl.enable(gl.SCISSOR_TEST);
    gl.scissor(
      Math.floor(x0 * K),
      Math.floor(cv.height - y1 * K),
      Math.ceil((x1 - x0) * K),
      Math.ceil((y1 - y0) * K),
    );
    gl.uniform1f(u.K, K);
    gl.uniform1f(u.Y, cv.height);
    gl.uniform1f(u.M, Math.max(1, S.melt));
    gl.uniform1i(u.N, P.length);
    gl.uniform4fv(
      u.B,
      P.flatMap(v => v.b),
    );
    gl.uniform4fv(
      u.C,
      P.flatMap(v => [...v.c, v.r]),
    );
    gl.uniform4fv(
      u.D,
      P.flatMap(v => [v.t, v.a, v.e, 0]),
    );
    gl.uniform4fv(
      u.G,
      P.flatMap(v => [...v.g, 0]),
    );
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    return key;
  }
  return {
    count: () => draws,
    size() {
      const w = Math.max(1, Math.round(1920 * k * devicePixelRatio)),
        h = Math.round((w * 9) / 16);
      if (cv.width !== w) {
        cv.width = w;
        cv.height = h;
        was = '';
        this.wake();
      }
    },
    wake(ms = 900) {
      const on = liquid() && start();
      cv.classList.toggle('on', on);
      chat.classList.toggle('nogl', liquid() && !on);
      if (!on) return;
      until = Math.max(until, performance.now() + ms);
      still = 0;
      if (!running) {
        running = true;
        last = performance.now();
        requestAnimationFrame(tick);
      }
    },
    splash(d) {
      if (!liquid() || calm || S.move === 'still') return;
      const x = d.offsetLeft + chat.offsetLeft,
        y = d.offsetTop + chat.offsetTop,
        c = rgb(getComputedStyle(d).getPropertyValue('--bgc'));
      for (let n = 0; n < 14; n++) {
        const a = Math.PI * (1.05 + (n / 14) * 0.95),
          v = 420 + Math.random() * 420;
        drops.push({
          x: x + 40 + Math.random() * d.offsetWidth * 0.8,
          y: y + 30,
          vx: Math.cos(a) * v * 0.7,
          vy: Math.sin(a) * v,
          r: 9 + Math.random() * 13,
          c,
          of: d,
          w: 0.12 + Math.random() * 0.1,
        });
      }
      this.wake(2000);
    },
  };
})();
