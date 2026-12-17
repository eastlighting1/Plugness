export interface Diagnostic {code:string; message:string; [key:string]:unknown}
export interface Options {signal?:AbortSignal}
export interface OpenOptions {endpoint?:string; tokenPath?:string; executable?:string; domain?:string; timeoutMs?:number}
export class PlugnessError extends Error {code:string; diagnostics:Diagnostic[]; data:unknown}
export interface Operations {[name:string]:(params?:Record<string,unknown>,options?:Options)=>Promise<unknown>}
export interface ConformanceOperations {
 normalize(value:unknown,names:Array<'time'|'pid'|'rand'|'paths'>,options?:Options & {input?:unknown;ignore?:string[]}):Promise<unknown>;
 call(params:Record<string,unknown>,options?:Options):Promise<unknown>;
 bless(params:Record<string,unknown>,options?:Options):Promise<unknown>;
}
export class Plugness {
 static open(root:string,options:OpenOptions):Promise<Plugness>;
 call(method:string,params?:Record<string,unknown>,options?:Options):Promise<unknown>;
 validate(params?:Record<string,unknown>,options?:Options):Promise<unknown>;
 plan(params?:Record<string,unknown>,options?:Options):Promise<unknown>;
 apply(params?:Record<string,unknown>,options?:Options):Promise<unknown>;
 run(blueprint:string,params:Omit<RunOptions,"blueprint">,options?:Options & {onApproval?:(request:ApprovalRequest)=>void|Promise<void>}):Promise<Session>;
 events():AsyncIterable<Record<string,unknown>>;
 close():Promise<void>;
 readonly reader:Operations; readonly ir:Operations; readonly live:Operations; readonly control:Operations;
 readonly approvals:Operations; readonly ledger:Operations; readonly tasks:Operations; readonly hub:Operations;
 readonly knowledge:KnowledgeOperations; readonly watch:WatchOperations; readonly trail:Operations; readonly cache:Operations; readonly hook:Operations; readonly conformance:ConformanceOperations;
}
export interface Plugness {
 drift(params?:Record<string,unknown>,options?:Options):Promise<unknown>;
 explain(params?:Record<string,unknown>,options?:Options):Promise<unknown>;
 diff(params?:Record<string,unknown>,options?:Options):Promise<unknown>;
 freeze(params?:Record<string,unknown>,options?:Options):Promise<unknown>;
 convert(params?:Record<string,unknown>,options?:Options):Promise<unknown>;
 goldenVerify(params?:Record<string,unknown>,options?:Options):Promise<unknown>;
 resume(params:{task_id?:string;taskId?:string;session_id?:string;sessionId?:string;timeout?:string;onApproval?:(request:any)=>unknown},options?:Options):Promise<Session>;
 doctor(params?:Record<string,unknown>,options?:Options):Promise<unknown>;
 serve(params?:Record<string,unknown>,options?:Options):Promise<unknown>;
}
export interface Plugness {
 readonly extensions:{rule(name:string,fn:(request:unknown)=>unknown|Promise<unknown>):Promise<()=>Promise<void>>;scanner(name:string,fn:(request:unknown)=>unknown|Promise<unknown>):Promise<()=>Promise<void>>;classifier(name:string,fn:(request:unknown)=>ClassifierResult|Promise<ClassifierResult>):Promise<()=>Promise<void>>};
}
export interface CallbackCacheAdapter {call(domain:string,operation:string,params:unknown,deadlineMs:number):unknown|Promise<unknown>;close():unknown|Promise<unknown>}
export interface CallbackCache {interface:'CacheStore';handshake(request:unknown):unknown|Promise<unknown>;create():CallbackCacheAdapter|Promise<CallbackCacheAdapter>;fixtures?:{stall(durationMs:number):Promise<unknown>}}
export interface Plugness {readonly backends:{use(name:string,impl:CallbackCache):Promise<{report:unknown;close():Promise<void>}>}}
export interface ApprovalRequest {requestId:string;tool:string;command:string|null;summary:string;expires:string;allow():Promise<void>;deny(reason:string):Promise<void>}
export type RunOptions = {blueprint:string;domain?:string;host?:'claude'|'codex';onApproval?:(request:ApprovalRequest)=>void|Promise<void>;signal?:AbortSignal} & ({brief:{from:string;values:Record<string,unknown>};brief_file?:never}|{brief?:never;brief_file:string});
export class Session {readonly id:string;readonly taskId?:string;readonly attemptId?:string;events():AsyncIterable<Record<string,unknown>>;result(params?:{wait?:boolean;timeout_ms?:number}):Promise<unknown>;cancel():Promise<unknown>;close():Promise<void>;readonly control:{stop():Promise<unknown>;pause():Promise<unknown>;resume(params?:Record<string,unknown>):Promise<unknown>;steer(text:string):Promise<unknown>;changeClass(value:string):Promise<unknown>}}
export interface Plugness {run(options:RunOptions):Promise<Session>;session(id:string):Session}
export interface KnowledgeResult {doc_id:string;version:string;location:{file:string;line_start:number;line_end:number};snippet:string;score:number}
export interface KnowledgeOperations {
 build(params?:{name?:string},options?:Options):Promise<{index_version:string;documents:number;chunks:number}>;
 search(params:{query:string;k?:number;index_version?:string;session?:string},options?:Options):Promise<{index_version:string;results:KnowledgeResult[]}>;
}
export interface WatchOperations {
 metrics(params?:{names?:string[];window?:string;blueprint?:string;session?:string},options?:Options):Promise<{metrics:Array<{name:string;unit:string;labels:{domain:string;blueprint:string;session:string};value:number;time:string}>;alarms:Array<{rule:string;state:string;since:string}>}>;
}

export interface ClassifierResult {scores:Record<string,number>}
