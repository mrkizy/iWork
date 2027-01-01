# 0060 让高刷新率 Mac 的任务树使用显示器刷新节奏（T-1、T-13、性能）

同一台 120 Hz Mac 上，`b65a357c` 的实包 WebView 可见。用 500 节点、十万条历史的隔离样本，在任务树静止时测 240 帧、连续点缩放控件测 300 帧。三轮静止 P95 都是 18 ms，缩放分别为 19、18、18 ms。即使每帧不做任务树工作，WebKit 每秒仍只送约 60 次回调。不能从耗时里扣掉静止值，也不能修改 16.7 ms 的阈值。

WebKit 的 [偏好定义](https://github.com/WebKit/WebKit/blob/main/Source/WTF/Scripts/Preferences/UnifiedWebPreferences.yaml) 有一个稳定的功能开关 `PreferPageRenderingUpdatesNear60FPSEnabled`。macOS 公共的 `WKPreferences` 没有对应属性。[WKPreferencesPrivate.h](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/API/Cocoa/WKPreferencesPrivate.h) 和 [_WKFeature.h](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/API/Cocoa/_WKFeature.h) 给出了按功能查询和设置的方式。

iWork 是个人使用、直接安装的桌面应用。只在有高刷显示器且 WebKit 提供该功能和兼容签名时，给窗口自己的偏好关闭上述 60 帧倾向。由系统决定实际刷新率，电量、其他应用负载或系统策略仍可能限制帧率。沿用现有的 objc2 和 AppKit 依赖。没有常驻刷新循环，不写系统或浏览器偏好，不修改厂商 CLI。普通屏幕、缺少功能或接口不兼容时保留 WebKit 默认行为。

代价是频繁缩放时可能多耗电，并使用了非公开的 WebKit 接口，未来版本可能收回它。若改为 App Store 分发，应先移除此适配或换成公开接口。回退只需移除单窗初始化。按同一显示器、托管脚本和压力库复测，保留全部帧样本。四任务、十六任务及其他平台分别记录。
