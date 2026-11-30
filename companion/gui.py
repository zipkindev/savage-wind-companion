"""A responsive Tk front end. Work stays off the UI thread; events return via a queue."""
import json
import os
import queue
import threading
import tkinter as tk
import webbrowser
from pathlib import Path
from tkinter import filedialog, messagebox, ttk

from . import ABOUT
from .core import Cancelled, atomic_json, read_json

FIELDS = [('base', 'Base game · XCI or NSP', False), ('update', 'BotW 1.9.0 update · NSP', False),
          ('dlc1', 'The Master Trials · NSP', False), ('dlc2', "The Champions’ Ballad · NSP", False),
          ('keys', 'Your prod.keys', False), ('hactool', 'Patched hactool executable', False),
          ('compiler', 'Optional llvm-mingw Clang 23.1.4 compiler override', False),
          ('work', 'Build files (temporary)', True), ('dest', 'Optional prepared game export', True),
          ('build', 'Application / build folder', True)]


def main(config_path=None):
    if os.name == 'nt':
        import ctypes
        ctypes.windll.shcore.SetProcessDpiAwareness(1)
    root = tk.Tk()
    root.title('Savage Wind Companion')
    width = min(1040, root.winfo_screenwidth() - 80)
    height = min(900, root.winfo_screenheight() - 100)
    root.geometry(f'{width}x{height}')
    root.minsize(min(760, width), min(680, height))
    style = ttk.Style(root)
    style.theme_use('clam')
    style.configure('.', font=('Segoe UI', 11), background='#15222b', foreground='#edf2f1')
    style.configure('TEntry', fieldbackground='#243640', foreground='#ffffff', padding=7)
    style.configure('TCombobox', fieldbackground='#243640', foreground='#ffffff')
    style.configure('TButton', padding=(14, 9))
    style.configure('Title.TLabel', font=('Segoe UI', 25, 'bold'))
    style.configure('Muted.TLabel', foreground='#b0c5c9')
    root.configure(background='#15222b')
    frame = ttk.Frame(root, padding=24)
    frame.pack(fill='both', expand=True)
    frame.columnconfigure(0, weight=1)
    title = ttk.Label(frame, text='SAVAGE WIND COMPANION', style='Title.TLabel')
    title.grid(row=0, column=0, sticky='w')
    frame.bind('<Configure>', lambda e: title.configure(wraplength=max(240, e.width - 230)))
    ttk.Label(frame, text='Your files. A local build. Ready to play.', style='Muted.TLabel').grid(row=1, column=0, sticky='w', pady=(4, 12))
    def about():
        dialog = tk.Toplevel(root)
        dialog.title('About Savage Wind Companion')
        body = ttk.Frame(dialog, padding=24)
        body.pack(fill='both', expand=True)
        ttk.Label(body, text=ABOUT, wraplength=650, justify='left').pack(anchor='w')
        ttk.Button(body, text='Savage Wind project ↗', command=lambda: webbrowser.open('https://github.com/Revivedx/SavageWindRecomp')).pack(anchor='w', pady=(12, 4))
        ttk.Button(body, text='TotK installer inspiration ↗', command=lambda: webbrowser.open('https://github.com/valentderah/totk-pc-recomp')).pack(anchor='w')
        ttk.Button(body, text='Close', command=dialog.destroy).pack(anchor='e', pady=(12, 0))
    ttk.Button(frame, text='About & credits', command=about).grid(row=0, column=1)
    scroll_area = ttk.Frame(frame)
    scroll_area.grid(row=2, column=0, columnspan=2, sticky='nsew')
    scroll_area.rowconfigure(0, weight=1)
    scroll_area.columnconfigure(0, weight=1)
    canvas = tk.Canvas(scroll_area, background='#15222b', highlightthickness=0, height=450)
    canvas.grid(row=0, column=0, sticky='nsew')
    scrollbar = ttk.Scrollbar(scroll_area, orient='vertical', command=canvas.yview)
    scrollbar.grid(row=0, column=1, sticky='ns')
    canvas.configure(yscrollcommand=scrollbar.set)
    form = ttk.Frame(canvas)
    form_window = canvas.create_window((0, 0), window=form, anchor='nw')
    form.bind('<Configure>', lambda e: canvas.configure(scrollregion=canvas.bbox('all')))
    canvas.bind('<Configure>', lambda e: canvas.itemconfigure(form_window, width=e.width))
    root.bind('<MouseWheel>', lambda e: canvas.yview_scroll(-1 if e.delta > 0 else 1, 'units'))
    form.columnconfigure(0, weight=1)
    recent = Path(os.environ.get('LOCALAPPDATA', str(Path.home()))) / 'Savage Wind Companion' / 'setup.local.json'
    config = read_json(config_path or recent, {})
    values = {}
    for i, (name, label, folder) in enumerate(FIELDS):
        ttk.Label(form, text=label, wraplength=540).grid(row=i * 2, column=0, sticky='w', pady=(5, 2))
        value = tk.StringVar(value=config.get(name, ''))
        values[name] = value
        ttk.Entry(form, textvariable=value).grid(row=i * 2 + 1, column=0, sticky='ew', padx=(0, 8))
        def browse(value=value, folder=folder):
            path = filedialog.askdirectory() if folder else filedialog.askopenfilename()
            if path:
                value.set(path)
        ttk.Button(form, text='Browse…', command=browse).grid(row=i * 2 + 1, column=1)
    bar = ttk.Frame(frame)
    bar.grid(row=3, column=0, columnspan=2, sticky='ew', pady=12)
    channel = tk.StringVar(value=config.get('channel', 'preview'))
    ttk.Label(bar, text='Release channel').pack(side='left', padx=(0, 8))
    ttk.Combobox(bar, textvariable=channel, values=('stable', 'preview'), state='readonly', width=10).pack(side='left')
    events = queue.Queue()
    cancel = threading.Event()
    running = [False]
    status = tk.StringVar(value='Choose your files to begin. Preview includes upstream prereleases.')
    ttk.Label(frame, textvariable=status, wraplength=850).grid(row=4, column=0, columnspan=2, sticky='w')
    progress = ttk.Progressbar(frame, maximum=1)
    progress.grid(row=5, column=0, columnspan=2, sticky='ew', pady=8)
    log = tk.Text(frame, height=7, background='#0e1920', foreground='#c4d9dc', font=('Consolas', 10), wrap='word')
    log.grid(row=6, column=0, columnspan=2, sticky='nsew')
    frame.rowconfigure(6, weight=1)
    frame.rowconfigure(2, weight=3)
    def worker(config):
        try:
            from .workflow import run
            run(config, events.put, cancel)
        except Cancelled:
            events.put(dict(event='error', message='Cancelled. Completed verified stages can be resumed.'))
        except Exception as e:
            events.put(dict(event='error', message=str(e)))
        finally:
            events.put(dict(event='idle'))
    def start():
        if running[0]:
            return
        config = {name: v.get().strip() for name, v in values.items()}
        if not all(value for name, value in config.items() if name != 'compiler'):
            messagebox.showerror('Missing inputs', 'Choose every input and output folder before starting.')
            return
        config['channel'] = channel.get()
        if not messagebox.askyesno('Set up selected release', 'Download and verify the selected published runtime, prepare your game, build it locally and activate it? Existing working versions are retained.'):
            return
        atomic_json(recent, config)
        running[0] = True
        cancel.clear()
        start_button.configure(state='disabled')
        threading.Thread(target=worker, args=(config,), daemon=True).start()
    start_button = ttk.Button(bar, text='Set up / resume / update', command=start)
    start_button.pack(side='right')
    ttk.Button(bar, text='Cancel', command=cancel.set).pack(side='right', padx=8)
    actions = ttk.Frame(frame)
    actions.grid(row=7, column=0, columnspan=2, sticky='ew', pady=(10, 5))
    def action(name):
        if running[0]:
            return
        def work():
            try:
                from .deployment import launch, rollback
                (launch if name == 'launch' else rollback)(values['build'].get())
                events.put(dict(event='step', step=name, state='done'))
            except Exception as e:
                events.put(dict(event='error', message=str(e)))
        threading.Thread(target=work, daemon=True).start()
    ttk.Button(actions, text='Launch game', command=lambda: action('launch')).pack(side='left')
    ttk.Button(actions, text='Roll back', command=lambda: action('rollback')).pack(side='left', padx=8)
    def open_logs():
        folder = Path(values['work'].get()) / 'logs'
        if folder.is_dir() and os.name == 'nt':
            os.startfile(folder)
        else:
            messagebox.showinfo('Logs', f'No logs folder is available at {folder}')
    ttk.Button(actions, text='Open logs', command=open_logs).pack(side='left')
    ttk.Button(actions, text='Savage Wind project ↗', command=lambda: webbrowser.open('https://github.com/Revivedx/SavageWindRecomp')).pack(side='right')
    ttk.Label(frame, text='Unofficial companion. Not affiliated with or endorsed by its maintainers or Nintendo.', style='Muted.TLabel', wraplength=880).grid(row=8, column=0, columnspan=2, sticky='w')
    def poll():
        while not events.empty():
            e = events.get_nowait()
            if e['event'] == 'idle':
                running[0] = False
                progress.stop()
                start_button.configure(state='normal')
                continue
            line = e.get('message') or f"{e.get('step', '')} {e.get('state', e['event'])}"
            status.set(line)
            if e['event'] == 'progress':
                progress.stop()
                progress.configure(mode='determinate')
                progress['value'] = e.get('fraction', 0)
            else:
                if e.get('state') in ('started', 'checking'):
                    progress.configure(mode='indeterminate')
                    progress.start(15)
                elif e.get('state') in ('done', 'skipped') or e['event'] in ('end', 'error'):
                    progress.stop()
                    progress.configure(mode='determinate')
                    progress['value'] = 1 if e['event'] != 'error' else 0
                log.insert('end', line + '\n')
                log.see('end')
        root.after(100, poll)
    def close():
        if running[0]:
            cancel.set()
            status.set('Stopping tools. Close the window after cancellation completes.')
        else:
            root.destroy()
    root.protocol('WM_DELETE_WINDOW', close)
    if os.environ.get('SWC_GUI_SELFTEST') == '1':
        root.after(100, about)
        root.after(1200, root.destroy)
    poll()
    root.mainloop()
