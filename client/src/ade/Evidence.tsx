import {For, Show, createSignal} from "solid-js";
import { Button } from "../ui/Button";
import { useView } from "./controller";
import { errorText,type FileRef,type LetterBody } from "./model";
import { Files,Notice,Rich } from "./Common";

export function Changes(props:{summary?:string;diff?:FileRef|null}){
  const v=useView();
  const [text,setText]=createSignal("");
  const [open,toggle]=createSignal(false);
  const [error,fail]=createSignal("");
  const [busy,load]=createSignal(false);
  async function show(){
    toggle(!open());
    if(!open()||text()||!props.diff)return;
    load(true);
    try{setText(new TextDecoder().decode(await v.io.file(props.diff)))}catch(e){fail(errorText(e))}finally{load(false)}
  }
  return <div class="changes">
    <Show when={props.summary}><pre>{props.summary}</pre></Show>
    <Show when={props.diff}>
      <div class="row wrap"><Button variant="link" onClick={show} disabled={busy()}>{open()?"收起差异":"查看完整差异"}</Button>
        <Files items={[props.diff!]}/></div>
      <Show when={open()}>
        <Show when={error()}><Notice bad>{error()}</Notice></Show>
        <pre class="diff"><For each={text().split("\n")}>{line=>
          <span classList={{added:line.startsWith("+"),deleted:line.startsWith("-")}}>{line}{"\n"}</span>
        }</For></pre>
      </Show>
    </Show>
  </div>;
}

export function Evidence(p:{body:LetterBody;files?:FileRef[]}){
  return <section class="evidence">
    <Show when={p.body.failure}><Notice bad>合入失败，{p.body.failure}</Notice></Show>
    <h3>结论</h3><Rich text={p.body.conclusion}/>
    <h3>改动摘要</h3><Changes summary={p.body.changes} diff={p.body.diff}/>
    <Show when={p.body.revision}><div class="sub path">提交　{p.body.revision}</div></Show>
    <h3>检查结果</h3><pre>{p.body.checks}</pre>
    <h3>验证方法</h3><Rich text={p.body.verify}/>
    <h3>遗留问题</h3><Rich text={p.body.remaining}/>
    <Files items={p.files} preview/>
  </section>;
}
