/* Original adapter for the upstream SAVAGEWIND_CC interface. MIT.
 * Retain complete output outside upstream's disposable .gamebuild directory.
 * On link commands, use equivalent forward-slash absolute paths: llvm-mingw
 * 23.1.4 otherwise double-escapes backslashes in large linker response files. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <wchar.h>
#include <wctype.h>

static BOOL write_all(HANDLE file, const char *data, DWORD length) {
    while (length) {
        DWORD written = 0;
        if (!WriteFile(file, data, length, &written, NULL) || !written) return FALSE;
        data += written;
        length -= written;
    }
    return TRUE;
}

static BOOL append_arg(wchar_t *out, size_t *used, const wchar_t *arg, BOOL paths) {
    if (*used) { if (*used >= 32766) return FALSE; out[(*used)++] = L' '; }
    if (*used >= 32766) return FALSE;
    out[(*used)++] = L'"';
    const wchar_t *path = *arg == L'@' ? arg + 1 : arg;
    BOOL absolute = paths && ((path[0] == L'\\' && path[1] == L'\\') ||
                    (iswalpha(path[0]) && path[1] == L':' && path[2] == L'\\'));
    while (*arg) {
        size_t slashes = 0;
        while (*arg == L'\\' && !absolute) { slashes++; arg++; }
        size_t copies = !*arg || *arg == L'"' ? slashes * 2 : slashes;
        if (*arg == L'"') copies++;
        while (copies--) { if (*used >= 32766) return FALSE; out[(*used)++] = L'\\'; }
        if (!*arg) break;
        if (*used >= 32766) return FALSE;
        out[(*used)++] = absolute && *arg == L'\\' ? L'/' : *arg;
        arg++;
    }
    if (*used >= 32766) return FALSE;
    out[(*used)++] = L'"';
    out[*used] = 0;
    return TRUE;
}

int wmain(int argc, wchar_t **argv) {
    BOOL linking = FALSE;
    for (int i = 1; i < argc; i++) if (!wcscmp(argv[i], L"-shared")) linking = TRUE;
    wchar_t compiler[32768], directory[32768], logpath[32768];
    if (!GetEnvironmentVariableW(L"SWC_REAL_CC", compiler, 32768) ||
        !GetEnvironmentVariableW(L"SWC_CC_LOG_DIR", directory, 32768)) {
        fputs("Companion compiler diagnostics: missing compiler/log configuration\n", stderr);
        return 125;
    }
    const wchar_t *tail = GetCommandLineW();
    if (*tail == L'"') {
        tail++;
        while (*tail && *tail != L'"') tail++;
        if (*tail) tail++;
    } else while (*tail && !iswspace(*tail)) tail++;
    while (iswspace(*tail)) tail++;
    size_t length = wcslen(compiler) + wcslen(tail) + 4;
    if (length > 32767) return 125;
    wchar_t *command = HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, 32768 * sizeof(wchar_t));
    if (!command) return 125;
    if (linking) {
        size_t used = 0;
        if (!append_arg(command, &used, compiler, FALSE)) return 125;
        for (int i = 1; i < argc; i++) if (!append_arg(command, &used, argv[i], TRUE)) return 125;
    } else swprintf(command, length, L"\"%ls\" %ls", compiler, tail);
    swprintf(logpath, 32768, L"%ls\\%ls-%lu-%llu.log", directory, linking ? L"link" : L"cc",
             (unsigned long)GetCurrentProcessId(), (unsigned long long)GetTickCount64());
    HANDLE log = CreateFileW(logpath, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                             NULL, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log == INVALID_HANDLE_VALUE) {
        fprintf(stderr, "Companion compiler diagnostics: log creation failed (%lu)\n", GetLastError());
        HeapFree(GetProcessHeap(), 0, command);
        return 125;
    }
    SECURITY_ATTRIBUTES security = {sizeof security, NULL, TRUE};
    HANDLE reader, writer;
    if (!CreatePipe(&reader, &writer, &security, 0)) return 125;
    SetHandleInformation(reader, HANDLE_FLAG_INHERIT, 0);
    STARTUPINFOW start = {0};
    start.cb = sizeof start;
    start.dwFlags = STARTF_USESTDHANDLES;
    start.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
    start.hStdOutput = writer;
    start.hStdError = writer;
    PROCESS_INFORMATION process = {0};
    BOOL ok = CreateProcessW(compiler, command, NULL, NULL, TRUE, CREATE_NO_WINDOW, NULL, NULL, &start, &process);
    CloseHandle(writer);
    HeapFree(GetProcessHeap(), 0, command);
    if (!ok) {
        fprintf(stderr, "Companion compiler diagnostics: compiler start failed (%lu)\n", GetLastError());
        CloseHandle(reader); CloseHandle(log);
        return 125;
    }
    char block[16384];
    DWORD count;
    HANDLE output = GetStdHandle(STD_OUTPUT_HANDLE);
    while (ReadFile(reader, block, sizeof block, &count, NULL) && count) {
        write_all(log, block, count);
        write_all(output, block, count);
    }
    CloseHandle(reader);
    WaitForSingleObject(process.hProcess, INFINITE);
    DWORD code = 125;
    GetExitCodeProcess(process.hProcess, &code);
    CloseHandle(process.hThread); CloseHandle(process.hProcess); CloseHandle(log);
    return (int)code;
}
