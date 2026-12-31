import {fireEvent,screen,waitFor} from "@solidjs/testing-library";
import {expect,it,vi} from "vitest";
import {display,click,task,sample} from "./test-kit";

it("T-1：后台 WebKit 暂停动画帧时，折叠后搜索能直接看到最后的节点",async()=>{
  const b=sample(1);
  for(let n=2;n<=11;n++)b.tasks["t"+n]=task(n,{parent:"t1",root:"t1",depth:2});
  vi.stubGlobal("requestAnimationFrame",()=>1);
  vi.stubGlobal("cancelAnimationFrame",()=>{});
  try{
    const {call}=display(b);
    click("任务树");
    const viewport=screen.getByRole("region",{name:"任务树画布"});
    Object.defineProperties(viewport,{clientWidth:{value:720},clientHeight:{value:720}});
    for(let i=0;i<5;i++)click("缩小");
    click("折叠子任务");
    call.mockResolvedValueOnce(["t11"]);
    fireEvent.input(screen.getByLabelText("搜索任务和执行记录"),{target:{value:"测试任务11"}});
    await screen.findByText("测试任务11");
    click(/测试任务11/);
    await waitFor(()=>expect(viewport.scrollTop).toBeGreaterThan(0));
    expect(screen.getByRole("button",{name:"测试任务11"})).toBeInTheDocument();
    expect(screen.getByRole("button",{name:"测试任务11"}).parentElement).toHaveClass("marked");
  }finally{vi.unstubAllGlobals()}
});
it("A-2：剪贴板文件名和内容同时送达桌面，超限在读取前拒绝",async()=>{
  const {io}=display();
  const bytes=new Uint8Array([0,1,254]);
  const f={name:"接口.txt",type:"text/plain",size:bytes.length,arrayBuffer:vi.fn(async()=>bytes.buffer)};
  const ref={id:"1",name:f.name,mime:f.type,sha256:"1",size:bytes.length};
  const upload=vi.fn(async()=>ref);
  io.upload=upload;
  const input=screen.getByLabelText("说出想法");
  fireEvent.paste(input,{clipboardData:{files:[f]}});
  await screen.findByText(f.name);
  expect(upload).toHaveBeenCalledWith(bytes,f.name);
  const oversized={...f,size:20*1024*1024+1};
  fireEvent.paste(input,{clipboardData:{files:[oversized]}});
  await screen.findByText(/20 MB/);
  expect(f.arrayBuffer).toHaveBeenCalledTimes(1);
  expect(upload).toHaveBeenCalledTimes(1);
});
it("A-1：未纳管文件夹的错误详情保留一键初始化，修改路径要重新检测",async()=>{
  const {call}=display();
  click("项目");
  fireEvent.click(screen.getByText("添加项目"));
  const path=screen.getByLabelText("目录路径");
  fireEvent.input(path,{target:{value:"/tmp/empty"}});
  call.mockRejectedValueOnce({code:"INVALID_ARGUMENT",message:"需要初始化",details:{reason:"initialization_required"}});
  click("添加");
  await screen.findByRole("button",{name:"初始化并添加"});
  fireEvent.input(path,{target:{value:"/tmp/second"}});
  expect(screen.queryByRole("button",{name:"初始化并添加"})).not.toBeInTheDocument();
  call.mockRejectedValueOnce({code:"INVALID_ARGUMENT",message:"需要初始化",details:{reason:"initialization_required"}});
  click("添加");
  fireEvent.click(await screen.findByRole("button",{name:"初始化并添加"}));
  await waitFor(()=>expect(call.mock.calls.some(([,op,args])=>op==="init_project"&&args?.path==="/tmp/second")).toBe(true));
});
