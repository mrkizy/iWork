import type {Letter,Task} from "./model";

export const CARD = {width:246,height:148,dx:304,dy:170,pad:38};
export interface NodeInfo {
  task:Task; children:NodeInfo[]; total:number; replies:number; done:number;
}
export interface Positioned { row:NodeInfo;x:number;y:number;folded:boolean }
export type Link = {x:number;y:number;endY:number};
export interface Layout {nodes:Positioned[];links:Link[];width:number;height:number}
export function forest(tasks:Task[],letters:Letter[]){
  const byId=new Map<string,NodeInfo>();
  for(const task of tasks)byId.set(task.id,{task,children:[],total:task.usage.total,replies:0,done:0});
  for(const l of letters){
    const row=byId.get(l.task);
    if(row&&l.state==="pending")row.replies++;
  }
  const rows=[...byId.values()].sort((a,b)=>a.task.created-b.task.created||a.task.id.localeCompare(b.task.id));
  for(const row of rows){
    const parent=byId.get(row.task.parent);
    if(parent){
      parent.children.push(row);
      if(row.task.status==="completed")parent.done++;
    }
  }
  for(const row of rows.sort((a,b)=>b.task.depth-a.task.depth)){
    const parent=byId.get(row.task.parent);
    if(parent)parent.total+=row.total;
  }
  return byId;
}

// 叶子顺序排布，父节点置于首尾孩子之间。深度最多五层。
export function layout(root:NodeInfo,folds:ReadonlyMap<string,boolean>):Layout {
  const nodes:Positioned[]=[];
  const links:Link[]=[];
  let nextY=CARD.pad;
  let width=0;
  const visit=(row:NodeInfo,depth:number):Positioned=>{
    const x=CARD.pad+depth*CARD.dx;
    const folded=folds.get(row.task.id)??(depth>0&&row.task.status==="completed");
    const children=folded?[]:row.children.map(c=>visit(c,depth+1));
    const y=children.length?(children[0].y+children[children.length-1].y)/2:nextY;
    if(!children.length)nextY+=CARD.dy;
    const node={x,y,row,folded};
    width=Math.max(width,x+CARD.width+CARD.pad);
    nodes.push(node);
    for(const c of children)links.push({x:x+CARD.width,y:y+CARD.height/2,endY:c.y+CARD.height/2});
    return node;
  };
  visit(root,0);
  return {nodes,links,width,height:nextY+CARD.pad};
}
export function ellipsisUsage(value:number){
  return value>=1000000?(value/1000000).toFixed(1)+"M":value>=10000?(value/1000).toFixed(1)+"k":String(value);
}
export function visible(layout:Layout,box:{x:number;y:number;w:number;h:number},zoom:number){
  const minX=box.x/zoom-CARD.dx,maxX=(box.x+box.w)/zoom+CARD.dx;
  const minY=box.y/zoom-CARD.dy,maxY=(box.y+box.h)/zoom+CARD.dy;
  return layout.nodes.filter(n=>n.x+CARD.width>=minX&&n.x<=maxX&&n.y+CARD.height>=minY&&n.y<=maxY);
}
export function linkPath(link:Link){
  const {x,y,endY}=link;
  const half=(CARD.dx-CARD.width)/2;
  return `M${x},${y} C${x+half},${y} ${x+half},${endY} ${x+2*half},${endY}`;
}
