function starfield(canvas, scale) {
  const gl = canvas.getContext("webgl2", { antialias: false, depth: false });
  if (!gl) return null;

  const program = gl.createProgram();
  function attach(type, source) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }

  attach(gl.VERTEX_SHADER, `#version 300 es
    uniform vec2 size;
    uniform float scale, progress;
    out vec3 tint;
    out float light, flare;
    flat out float cells;

    float hash(uint n) {
      n ^= n >> 16;
      n *= 0x7feb352du;
      n ^= n >> 15;
      n *= 0x846ca68bu;
      n ^= n >> 16;
      return float(n) / 4294967296.;
    }

    void main() {
      uint i = uint(gl_VertexID) * 7u;
      float angle = hash(i) * 3.141593;
      float depth = hash(i+1u);
      float power = hash(i+2u);
      float hue = hash(i+3u);
      float radius = length(vec2(size.x * .5, size.y));
      float travel = progress * (1.02 + .65 * depth);
      float r = travel * (.21 + .76 * sqrt(hash(i+4u))) + progress * progress * .46;
      vec2 ray = vec2(cos(angle), sin(angle));
      vec2 pos = ray * r * radius;
      gl_Position = vec4(pos / size * 2. - vec2(0., 1.), 0., 1.);
      flare = pow(power, 70.);
      cells = 1. + 2. * floor(power * power * 2. + 12. * flare);
      gl_PointSize = scale * cells * 2.;
      tint = mix(vec3(.35,.64,1.), vec3(1.,.96,.92), smoothstep(.04,.5,hue));
      tint = mix(tint, vec3(1.,.42,.18), smoothstep(.6,1.,hue));
      light = (.21 + power * .78) * (.76 + .24 * sin(hash(i+5u) * 80. + progress * 18.));
      light *= smoothstep(.025, .30, progress) * (1. - smoothstep(.57, 1., progress));
    }`);
  attach(gl.FRAGMENT_SHADER, `#version 300 es
    precision highp float;
    in vec3 tint;
    in float light, flare;
    flat in float cells;
    out vec4 pixel;
    const float bayer[16] = float[16](0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.);
    void main() {
      // Keep the dither anchored to each moving star.
      vec2 cell = floor(gl_PointCoord * cells) - floor(cells * .5);
      ivec2 index = ivec2(mod(abs(cell), 4.));
      float threshold = (bayer[index.y * 4 + index.x] + .5) / 16.;
      vec2 p = abs(cell) * 2. / cells;
      float r = length(p);
      float halo = exp(-r * 4.6);
      float rays = (1. - smoothstep(.54, 1., r)) * exp(-min(p.x, p.y) * (5. + 25. * r));
      float coverage = max(halo, rays * (.25 + flare));
      float alpha = smoothstep(threshold - .08, threshold + .08, coverage) * light;
      vec3 color = mix(tint, vec3(1.), .82 * flare * halo);
      pixel = vec4(color, 1.) * alpha;
    }`);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE);
  gl.uniform2f(gl.getUniformLocation(program, "size"), canvas.width, canvas.height);
  gl.uniform1f(gl.getUniformLocation(program, "scale"), scale);
  const progress = gl.getUniformLocation(program, "progress");
  const count = Math.min(12000, Math.round(canvas.clientWidth * canvas.clientHeight / 122));
  return t => {
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform1f(progress, t);
    gl.drawArrays(gl.POINTS, 0, Math.round(count * Math.min(1, t * 5)));
  };
}
