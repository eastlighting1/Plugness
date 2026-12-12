import test from 'node:test';
import assert from 'node:assert/strict';
import {difference} from './conformance-compare.mjs';
test('subset preserves whole-array equality under Annex F',()=>{
 assert.equal(difference({steps:[{result:{revision:1,extra:true}}]},{steps:[{result:{revision:1}}]},true).pointer,'/steps/0/result/extra');
 assert.equal(difference({steps:[{result:{revision:2}}]},{steps:[{result:{revision:1}}]},true).pointer,'/steps/0/result/revision');
 assert.equal(difference({steps:[]},{steps:[{}]},true).pointer,'/steps/0');
 assert.equal(difference({steps:[{},{}]},{steps:[{}]},true).pointer,'/steps/1');
});
test('full surface parity never ignores extras or changes null and missing',()=>{
 assert.equal(difference({steps:[{x:1,extra:true}]},{steps:[{x:1}]},false).pointer,'/steps/0/extra');
 assert.equal(difference({x:null},{},true),null);
 assert.equal(difference({},{x:null},true).pointer,'/x');
 assert.equal(difference({'a/b':1},{'a/b':2}).pointer,'/a~1b');
});
