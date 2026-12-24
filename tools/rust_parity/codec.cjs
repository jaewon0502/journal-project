// Shared JSON encoding for JavaScript values that plain JSON would lose.
'use strict';
function encode(value) {
  if (value === undefined) return {$undefined: true};
  if (typeof value === 'function') return {$function: true};
  if (typeof value === 'bigint') return {$bigint: value.toString()};
  if (typeof value === 'number' && !Number.isFinite(value)) return {$number: String(value)};
  if (value instanceof Set) return {$set: [...value].map(encode)};
  if (value instanceof Map) return {$map: [...value].map(pair => pair.map(encode))};
  if (Array.isArray(value)) return Array.from(value, encode);
  if (value && typeof value === 'object')
    return Object.fromEntries(Object.entries(value).filter(([, v]) => v !== undefined).map(([k, v]) => [k, encode(v)]));
  return value;
}
function decode(value) {
  if (Array.isArray(value)) return value.map(decode);
  if (!value || typeof value !== 'object') return value;
  if ('$undefined' in value) return undefined;
  if ('$bigint' in value) return BigInt(value.$bigint);
  if ('$number' in value) return Number(value.$number);
  if ('$set' in value) return new Set(value.$set.map(decode));
  if ('$map' in value) return new Map(value.$map.map(pair => pair.map(decode)));
  return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, decode(v)]));
}
const modules = ['fiscal', 'fiscal-table', 'period', 'columns', 'transcript', 'trend'];
module.exports = {encode, decode, modules};
