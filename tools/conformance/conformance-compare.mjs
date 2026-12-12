export function difference(actual,expected,subset=false,pointer=''){
 if(subset&&expected!==null&&!Array.isArray(expected)&&typeof expected==='object'&&actual!==null&&!Array.isArray(actual)&&typeof actual==='object'){
  for(const key of Object.keys(expected)){const p=pointer+'/'+key.replaceAll('~','~0').replaceAll('/','~1');if(!Object.hasOwn(actual,key))return {pointer:p,actual:null,expected:expected[key]};const d=difference(actual[key],expected[key],true,p);if(d)return d;}return null;
 }
 if(JSON.stringify(actual)===JSON.stringify(expected))return null;
 if(Array.isArray(actual)!==Array.isArray(expected))return {pointer,actual,expected};
 if(actual!==null&&expected!==null&&typeof actual==='object'&&typeof expected==='object'){
  const keys=Array.isArray(actual)&&Array.isArray(expected)?Array.from({length:Math.max(actual.length,expected.length)},(_,i)=>String(i)):[...new Set([...Object.keys(actual),...Object.keys(expected)])].sort();
  for(const key of keys){const p=pointer+'/'+key.replaceAll('~','~0').replaceAll('/','~1');if(!Object.hasOwn(actual,key)||!Object.hasOwn(expected,key))return {pointer:p,actual:actual[key]??null,expected:expected[key]??null};const d=difference(actual[key],expected[key],false,p);if(d)return d;}return null;
 }
 return {pointer,actual:actual??null,expected:expected??null};
}
