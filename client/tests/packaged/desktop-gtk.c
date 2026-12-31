// Linux 的托管界面测试。只供独立测试副本加载，产品和安装包均不链接此文件。
// 复用 macOS 测试的页面操作，WebKit 脚本位于隔离世界，不能调用应用内部接口。
#include <gtk/gtk.h>
#include <unistd.h>
#include <webkit2/webkit2.h>

static gchar *directory;
static gchar *body;
static gboolean in_flight;
static unsigned int slot = 1;

static WebKitWebView *find_view(GtkWidget *widget) {
    if (WEBKIT_IS_WEB_VIEW(widget)) {
        WebKitWebView *view = WEBKIT_WEB_VIEW(widget);
        const char *uri = webkit_web_view_get_uri(view);
        if (uri && g_str_has_prefix(uri, "tauri://localhost") && !webkit_web_view_is_loading(view))
            return view;
        return NULL;
    }
    if (!GTK_IS_CONTAINER(widget)) return NULL;
    g_autoptr(GList) children = gtk_container_get_children(GTK_CONTAINER(widget));
    for (GList *child = children; child; child = child->next) {
        WebKitWebView *view = find_view(GTK_WIDGET(child->data));
        if (view) return view;
    }
    return NULL;
}

static void completed(GObject *web, GAsyncResult *response, gpointer unused) {
    (void)unused;
    g_autoptr(GError) error = NULL;
    g_autoptr(JSCValue) result = webkit_web_view_call_async_javascript_function_finish(
        WEBKIT_WEB_VIEW(web), response, &error);
    g_autofree gchar *json = result ? jsc_value_to_json(result, 0) : NULL;
    if (error) g_warning("WebKit test step %u: %s", slot, error->message);
    g_autofree gchar *path = g_strdup_printf("%s/steps/%05u.result", directory, slot);
    if (!g_file_set_contents(path, json ? json : "{\"error\":\"WebKit test evaluation failed\"}", -1, NULL))
        g_error("Cannot write step result");
    slot++;
    in_flight = FALSE;
}

static gboolean poll_step(gpointer unused) {
    (void)unused;
    if (in_flight) return G_SOURCE_CONTINUE;
    g_autofree gchar *request = g_strdup_printf("%s/steps/%05u.json", directory, slot);
    if (!g_file_test(request, G_FILE_TEST_IS_REGULAR)) return G_SOURCE_CONTINUE;
    g_autoptr(GList) windows = gtk_window_list_toplevels();
    for (GList *item = windows; item; item = item->next) {
        WebKitWebView *view = find_view(GTK_WIDGET(item->data));
        if (!view) continue;
        g_autofree gchar *params = NULL;
        if (!g_file_get_contents(request, &params, NULL, NULL)) g_error("Cannot read step");
        GVariantBuilder args;
        g_variant_builder_init(&args, G_VARIANT_TYPE_VARDICT);
        g_variant_builder_add(&args, "{sv}", "payload", g_variant_new_string(params));
        g_variant_builder_add(&args, "{sv}", "slot", g_variant_new_int32(slot));
        g_autoptr(GVariant) input = g_variant_ref_sink(g_variant_builder_end(&args));
        in_flight = TRUE;
        webkit_web_view_call_async_javascript_function(view, body, -1, input,
            "iWorkDesktopTests", NULL, NULL, completed, NULL);
        break;
    }
    return G_SOURCE_CONTINUE;
}

static gboolean same_path(const gchar *actual, const gchar *part) {
    g_autofree gchar *expected = g_build_filename(directory, part, NULL);
    return g_strcmp0(actual, expected) == 0;
}

G_MODULE_EXPORT void gtk_module_init(gint *argc, gchar ***argv) {
    (void)argc;
    (void)argv;
    const gchar *root = g_getenv("IWORK_TEST_RUN");
    if (!root || !g_path_is_absolute(root) || directory) return;
    directory = g_strdup(root);
    g_autofree gchar *exe = g_file_read_link("/proc/self/exe", NULL);
    if (!same_path(exe, "iwork/iwork-client") ||
        !same_path(g_getenv("IWORK_DATA_DIR"), "data") ||
        !same_path(g_getenv("IWORK_WORK_ROOT"), "work")) return;
    g_autofree gchar *path = g_build_filename(directory, "desktop.js", NULL);
    if (!g_file_get_contents(path, &body, NULL, NULL)) g_error("Missing test resources");
    g_timeout_add(100, poll_step, NULL);
}
