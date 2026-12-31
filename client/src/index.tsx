/* @refresh reload */
import { render } from "solid-js/web";
import { transport } from "./bridge/call";
import { App } from "./ade/App";
import "./ui/theme";
import "./ade/app.css";

const root=document.getElementById("root");
if(!root)throw new Error("缺少根窗口");
render(()=><App io={transport}/>,root);
