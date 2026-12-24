// Math.log as Chrome computes it: fdlibm without fused multiply-add.
//
// Search scores are sums of logarithms, so the last bit can decide the order of
// two passages. Node on Apple silicon fuses multiply and add inside Math.log and
// Chrome does not, on the same machine. Editors use a browser, so its order is
// the expected one. PARITY_LOG=node keeps the logarithm of the running Node.
'use strict';
const float = new Float64Array(1), words = new Int32Array(float.buffer); // little-endian: [low, high]
const HI = 6.93147180369123816490e-01, LO = 1.90821492927058770002e-10;
const [L1, L2, L3, L4, L5, L6, L7] = [6.666666666666735130e-01, 3.999999999940941908e-01, 2.857142874366239149e-01,
  2.222219843214978396e-01, 1.818357216161805012e-01, 1.531383769920937332e-01, 1.479819860511658591e-01];
const native = Math.log;
function log(x) {
  if (!(x >= 2.2250738585072014e-308 && x < Infinity)) return native(x);
  float[0] = x;
  const high = words[1] & 0xfffff, carry = high + 0x95f64 & 0x100000;
  const k = (words[1] >> 20) - 1023 + (carry >> 20);
  words[1] = high | carry ^ 0x3ff00000;
  const f = float[0] - 1;
  if ((0xfffff & 2 + high) < 3) {
    if (f === 0) return k === 0 ? 0 : k * HI + k * LO;
    const r = f * f * (0.5 - 0.33333333333333333 * f);
    return k === 0 ? f - r : k * HI - ((r - k * LO) - f);
  }
  const s = f / (2 + f), z = s * s, w = z * z;
  const r = z * (L1 + w * (L3 + w * (L5 + w * L7))) + w * (L2 + w * (L4 + w * L6));
  if ((high - 0x6147a | 0x6b851 - high) > 0) {
    const half = 0.5 * f * f;
    return k === 0 ? f - (half - s * (half + r)) : k * HI - ((half - (s * (half + r) + k * LO)) - f);
  }
  return k === 0 ? f - s * (f - r) : k * HI - ((s * (f - r) - k * LO) - f);
}
if (process.env.PARITY_LOG !== 'node') Math.log = log;
