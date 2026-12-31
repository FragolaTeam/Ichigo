/*
 * ichigo-ticket.exe: starts a game that only runs when its launcher hands it a "ticket".
 * SPDX-License-Identifier: GPL-3.0-or-later
 *
 * Usage:  ichigo-ticket.exe <game exe> [args...]
 *
 * Environment (set by `ichigo-launcher/src/ticket.rs`, which decides every value):
 *   ICHIGO_TICKET_NAME          name of the shared-memory mapping to create
 *   ICHIGO_TICKET_PAYLOAD       ASCII text the game reads from the mapping
 *   ICHIGO_TICKET_SIZE          size of the mapping in bytes (decimal)
 *   ICHIGO_TICKET_CWD           working directory of the game
 *
 * The mapping only exists while a handle to it is open, so this program creates it, starts the
 * game and stays until the game ends. Everything after its own name is passed on untouched, so
 * the quoting Wine built for the arguments is preserved.
 *
 * Built without a C runtime (see build.sh): only kernel32.
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#define TEXT_MAX 32768

static WCHAR name[512], cwd[TEXT_MAX], command[TEXT_MAX];
static char payload[TEXT_MAX];
static char line[512];

static void say(const char *text)
{
    DWORD written;
    WriteFile(GetStdHandle(STD_ERROR_HANDLE), text, (DWORD)lstrlenA(text), &written, NULL);
}

static void say_number(const char *text, DWORD number)
{
    char digits[11];
    int at = 10, length = lstrlenA(text);

    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + number % 10);
        number /= 10;
    } while (number);

    lstrcpynA(line, text, 400);
    if (length > 399)
        length = 399;
    lstrcpynA(line + length, digits + at, 11);
    lstrcatA(line, "\n");
    say(line);
}

static DWORD variable(const WCHAR *key, WCHAR *into, DWORD capacity)
{
    DWORD length = GetEnvironmentVariableW(key, into, capacity);
    if (length == 0 || length >= capacity) {
        into[0] = 0;
        return 0;
    }
    return length;
}

static DWORD decimal(const WCHAR *text)
{
    DWORD value = 0;
    while (*text >= L'0' && *text <= L'9' && value < 1000000)
        value = value * 10 + (DWORD)(*text++ - L'0');
    return value;
}

/* The command line without this program's own name (quoted or not). */
static const WCHAR *arguments(const WCHAR *text)
{
    if (*text == L'"') {
        for (text++; *text && *text != L'"'; text++)
            ;
        if (*text)
            text++;
    } else {
        while (*text && *text != L' ' && *text != L'\t')
            text++;
    }
    while (*text == L' ' || *text == L'\t')
        text++;
    return text;
}

static DWORD run(void)
{
    WCHAR size_text[16];
    DWORD size, length, code = 1;
    const WCHAR *rest = arguments(GetCommandLineW());
    STARTUPINFOW startup;
    PROCESS_INFORMATION process;
    HANDLE mapping;
    char *view;
    int i;

    length = GetEnvironmentVariableA("ICHIGO_TICKET_PAYLOAD", payload, TEXT_MAX);
    variable(L"ICHIGO_TICKET_SIZE", size_text, 16);
    size = decimal(size_text);
    if (!*rest || !length || length >= TEXT_MAX || !size || length >= size ||
        !variable(L"ICHIGO_TICKET_NAME", name, 512)) {
        say("[ticket] incomplete ticket: the game was not started\n");
        return 1;
    }

    mapping = CreateFileMappingW(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, size, name);
    view = mapping ? (char *)MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, size) : NULL;
    if (!view) {
        say_number("[ticket] could not create the shared memory, win32 error ", GetLastError());
        return 1;
    }
    for (i = 0; i < (int)length; i++)
        view[i] = payload[i];
    view[length] = 0;

    /* CreateProcessW may write into the command line, so it gets a copy. */
    if (lstrlenW(rest) >= TEXT_MAX) {
        say("[ticket] the command line is too long\n");
        return 1;
    }
    lstrcpyW(command, rest);
    startup.cb = sizeof(startup);
    startup.lpReserved = NULL;
    startup.lpDesktop = NULL;
    startup.lpTitle = NULL;
    startup.dwFlags = 0;
    startup.cbReserved2 = 0;
    startup.lpReserved2 = NULL;

    if (!CreateProcessW(NULL, command, NULL, NULL, TRUE, 0, NULL,
                        variable(L"ICHIGO_TICKET_CWD", cwd, TEXT_MAX) ? cwd : NULL,
                        &startup, &process)) {
        say_number("[ticket] could not start the game, win32 error ", GetLastError());
        return 1;
    }
    say_number("[ticket] shared memory ready, game started with pid ", process.dwProcessId);
    WaitForSingleObject(process.hProcess, INFINITE);
    GetExitCodeProcess(process.hProcess, &code);
    say_number("[ticket] game exited with code ", code);

    CloseHandle(process.hThread);
    CloseHandle(process.hProcess);
    UnmapViewOfFile(view);
    CloseHandle(mapping);
    return code;
}

void entry(void)
{
    ExitProcess(run());
}
