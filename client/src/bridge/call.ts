// WebView 统一出口。原始载荷和通道均经 Tauri 自身的 IPC。
import { Channel,invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { create, fromBinary, toBinary } from "@bufbuild/protobuf";
import { AdePastedFileSchema, AdeViewPatchSchema,type AdeViewPatch } from "../gen/iwork/v1/ade_pb";
import type {FileRef} from "../ade/model";

type Command = "attach"|"upload"|"ui_intent";
type Args = Record<string,unknown>;
function native(command:Command,body:Args|Uint8Array):Promise<unknown>{return invoke(command, body)}
function bytes(value:unknown){
  if(value instanceof ArrayBuffer)return new Uint8Array(value);
  if(value instanceof Uint8Array)return value;
  if(Array.isArray(value))return new Uint8Array(value as number[]);
  throw new Error("收到无法解析的本机回包");
}
const utf8=new TextDecoder();
export function json<T>(data:Uint8Array):T{return JSON.parse(utf8.decode(data)) as T;}
export interface Transport {
  call<T>(action:string,op:string,args?:Args):Promise<T>;
  file(ref:FileRef):Promise<Uint8Array>;
  upload(bytes:Uint8Array,name:string):Promise<FileRef>;
  attach(onFrame:(patch:AdeViewPatch)=>void,onFocus:()=>void,onDrop:(d:{directory?:string;files?:FileRef[]})=>void,error:(e:unknown)=>void):Promise<()=>void>;
}
export const transport:Transport={
  async call(action,op,args={}){return json(bytes(await native("ui_intent",{action,op,args})))},
  async file(ref){return bytes(await native("ui_intent",{action:"query",op:"file",args:{keyword:JSON.stringify(ref)}}))},
  async upload(data,name){
    const file=create(AdePastedFileSchema,{name,data});
    return await native("upload",toBinary(AdePastedFileSchema,file)) as FileRef;
  },
  async attach(onFrame,onFocus,onDrop,error){
    const events=new Channel<unknown>();
    events.onmessage=(data)=>{
      try{onFrame(fromBinary(AdeViewPatchSchema,bytes(data)))}catch(e){error(e)}
    };
    const offs=await Promise.all([
      listen("focus-idea",onFocus),
      listen<string>("native-error",e=>error(e.payload)),
      listen<{directory?:string;files?:FileRef[]}>("dropped",e=>onDrop(e.payload)),
    ]);
    await native("attach",{events});
    return ()=>offs.forEach(off=>off());
  },
};
