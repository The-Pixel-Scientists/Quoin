// SPDX-License-Identifier: AGPL-3.0-or-later

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { LicencesDialog } from '../shell/LicencesDialog.tsx';
import { RenameDialog } from '../shell/RenameDialog.tsx';
import { UpdateDialog, useUpdateNotice } from '../shell/updates.tsx';
import { ShortcutsDialog } from '../ui/ShortcutsDialog.tsx';
import { CommandPalette } from '../shell/CommandPalette.tsx';
import type { Command } from '../shell/CommandPalette.tsx';
import { closeWindow, inDesktop, listenForDrops, listenToShell, newWindow, pressMenuKey, setWindowUnsaved, pickDocument, pickFolder, pickImportFile, checkImport, pickReviewedFile, pickWordTemplate, pickNewFolder, pickSavePath, printPages, recentDocuments, takePendingOpens } from '../shell/desktop.ts';
import { BringBack } from '../shell/BringBack.tsx';
import { CloseAsk } from '../shell/CloseAsk.tsx';
import { KeptDifference } from '../shell/KeptVersion.tsx';
import { NotSavedAsk } from '../shell/NotSavedAsk.tsx';
import { ImportDropped } from '../shell/ImportDropped.tsx';
import { ImportNotes } from '../shell/ImportNotes.tsx';
import { GuidePanel } from '../guide/GuidePanel.tsx';
import { useGuide } from '../guide/useGuide.ts';
import { EXPORT_CHOICES, ExportDialog } from '../shell/ExportDialog.tsx';
import { SendDialog } from '../shell/SendDialog.tsx';
import { SaveTemplateDialog, STARTER_WORDS, StarterDialog, starterFor, useStarters } from '../shell/StarterDialog.tsx';
import type { ExportChoice } from '../shell/ExportDialog.tsx';
import { FirstOpen, PreferencesDialog } from '../shell/Preferences.tsx';
import type { PreferencesPart } from '../shell/Preferences.tsx';
import { Shell } from '../shell/Shell.tsx';
import { MENU_KEYS, keysFor, matches, setActiveShortcuts, shortcutGroups } from '../shell/shortcuts.ts';
import type { ShortcutCommand } from '../shell/shortcuts.ts';
import { isWindows } from '../ui/icons.tsx';
import { hintAfterClick, learnt } from './hints.ts';
import { goToPart, watchParts } from '../shell/parts.ts';
import { Toasts } from '../shell/Toasts.tsx';
import { Icon } from '../ui/icons.tsx';
import { QuoinMark } from '../ui/QuoinMark.tsx';
import { ZOOMS } from '../preview/PagePreview.tsx';
import { keepingPlace, nextSize, useWheelZoom, zoomedAt } from './zoom.ts';
import type { Zoomed } from './zoom.ts';
import { READING_SIZE, READING_SIZES } from './prefs.ts';
import type { Zoom } from '../preview/PagePreview.tsx';
import { desktopBackend, sampleBackend } from './backend.ts';
import type { Backend, Copies, ParcelWith, Sample } from './backend.ts';
import { DocumentView } from './DocumentView.tsx';
import type { TakeFiles } from './DocumentView.tsx';
import { CAN_DROP, dropKind, filesIn, hasFiles, isParcel, landShellDrop, takeShellDrops } from './drops.ts';
import { presetFromToml } from '../layout/presetFile.ts';
import { PANELS } from '../layout/presets.ts';
import type { PanelId, Preset } from '../layout/presets.ts';
import { useWorkspace } from '../layout/useWorkspace.ts';
import { runEditCommand } from '../shell/editCommands.ts';
import { LOOK_FILE } from '../template/look.ts';
import { VersionsDialog } from '../versions/VersionsView.tsx';
import { OpenPublished } from '../versions/OpenPublished.tsx';
import { useVersions } from '../versions/useVersions.ts';
import { PrintCopiesDialog } from './PrintCopiesDialog.tsx';
import { StoreProvider, useStore } from './store.tsx';
import type { Page } from './store.tsx';
import { PrintPages } from '../preview/PrintPages.tsx';

const report = (say: (t: string, tone: 'danger') => void) => (e: unknown) => say(e instanceof Error ? e.message : String(e), 'danger');

function Window() {
  const { backend, doc, loading, changing, openPath, createAt, importAt, openSample, askBeforeReplacing, saveAsAt, rename, save, saveQuietly, owed, exportAs, remarks, parcelContents, sendAs, changedOnDisk, replaceOnDisk, say, nameOf, prefs, setPrefs, unsaved, findings, pages, drawnPages, everyCopy } = useStore();
  const expert = prefs.mode === 'expert';
  const expertNow = useRef(expert);
  expertNow.current = expert;
  const warnPresets = useCallback((text: string) => say(text, 'neutral'), [say]);
  /** Presets the open document suggests (issue #42). */
  const [suggested, setSuggested] = useState<Preset[]>([]);
  const workspace = useWorkspace(expert, warnPresets, undefined, suggested);
  const root = doc?.root;
  useEffect(() => {
    setSuggested([]);
    if (!root || !backend.documentPresets) return;
    let live = true;
    backend.documentPresets().then(
      (files) => {
        if (!live) return;
        const got: Preset[] = [];
        for (const f of files) {
          const read = presetFromToml(f.text);
          if (!read.ok) {
            say(`The document’s workspace preset ${f.id}.toml was skipped. ${read.error}`);
            continue;
          }
          for (const w of read.warnings) say(`${read.preset.name}: ${w}`);
          got.push({ id: `doc-${f.id}`, ...read.preset, document: true });
        }
        setSuggested(got);
        if (got.length > 0 && expertNow.current) {
          const names = got.map((p) => p.name).join(', ');
          say(got.length === 1 ? `This document suggests the ${names} workspace. Choose it under Workspace.` : `This document suggests these workspaces: ${names}. Choose one under Workspace.`);
        }
      },
      () => setSuggested([]),
    );
    return () => {
      live = false;
    };
  }, [root, backend, say]);
  const { toggle } = workspace;
  const preview = workspace.layout.preview !== 'hidden';
  const desktop = backend.kind === 'desktop';
  // Versions (issue #29): a panel in Expert, a dialog in Basic.
  const [versionsOpen, setVersionsOpen] = useState(false);
  const [versionAsked, setVersionAsked] = useState(0);
  const checkShown = workspace.layout.check !== 'hidden';
  const canVersion = backend.versions !== undefined && doc !== null;
  const versionsShown = canVersion && (expert ? workspace.layout.versions !== 'hidden' : versionsOpen);
  const versions = useVersions(versionsShown);
  const toggleVersions = useCallback(() => {
    if (expert) toggle('versions');
    else setVersionsOpen((o) => !o);
  }, [expert, toggle]);
  /** Shows the versions with the cursor in the note. */
  const askVersion = useCallback(() => {
    if (!canVersion) return;
    if (!versionsShown) toggleVersions();
    setVersionAsked((n) => n + 1);
  }, [canVersion, versionsShown, toggleVersions]);
  /** Goes back to the writing, while the pages are in front of it. */
  const [leavePages, setLeavePages] = useState<(() => void) | null>(null);
  /** Shows the comments, or puts them away (#298). They are beside the writing, so they are not to be seen while the pages are in front of it. */
  const toggleComments = useCallback(() => {
    const shown = workspace.layout.comments !== 'hidden';
    leavePages?.();
    if (!leavePages || !shown) toggle('comments');
  }, [leavePages, toggle, workspace.layout.comments]);
  const commentActions = useRef(toggleComments);
  commentActions.current = toggleComments;
  const versionActions = useRef({ askVersion, toggleVersions });
  versionActions.current = { askVersion, toggleVersions };
  /** Set while asking about unsaved writing as the window closes (true when quitting). */
  const [closing, setClosing] = useState<boolean | null>(null);
  const isUnsaved = unsaved.length > 0;
  const saveQuietlyRef = useRef(saveQuietly);
  saveQuietlyRef.current = saveQuietly;
  useEffect(() => {
    if (desktop) void setWindowUnsaved(isUnsaved || owed).catch(report(say));
  }, [desktop, isUnsaved, owed, say]);
  const [palette, setPalette] = useState(false);
  /** Opens Find anything, or closes it. Not over another dialog: what it did would be done behind that. */
  const find = useCallback(() => {
    const over = document.querySelector('[role="dialog"]:not([data-palette]), [role="alertdialog"]');
    setPalette((p) => !p && !over);
  }, []);
  /** What the writing on screen can have done to it, for Find anything (#299). */
  const writingTools = useRef<Command[]>([]);
  const [shortcuts, setShortcuts] = useState(false);
  const guide = useGuide();
  const toggleGuide = guide.toggle;
  const openGuide = guide.open;
  const toggleGuideRef = useRef(toggleGuide);
  toggleGuideRef.current = toggleGuide;
  const [licences, setLicences] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [updating, setUpdating] = useState(false);
  useUpdateNotice(() => setUpdating(true));
  const [preferences, setPreferences] = useState<boolean | PreferencesPart>(false);
  const [focus, setFocus] = useState(false);
  const [zoom, setZoom] = useState<Zoom>(null);
  const fitted = useRef(1);
  const onFit = useCallback((z: number) => {
    fitted.current = z;
  }, []);
  const [recent, setRecent] = useState<string[]>([]);

  const size = useRef(prefs.readingSize);
  size.current = prefs.readingSize;
  const zoomBy = useCallback(
    (step: number, on: Zoomed | null = zoomedAt()) => {
      // From where the pages are now, fitted or not.
      if (on === 'pages') return setZoom((current) => nextSize(ZOOMS, current ?? fitted.current, step));
      const next = nextSize(READING_SIZES, size.current, step);
      if (next !== size.current) keepingPlace(() => setPrefs({ readingSize: next }));
    },
    [setPrefs],
  );
  const zoomBack = useCallback(() => {
    if (zoomedAt() === 'pages') setZoom(null);
    else keepingPlace(() => setPrefs({ readingSize: READING_SIZE }));
  }, [setPrefs]);
  useWheelZoom(zoomBy);

  const failed = useMemo(() => report(say), [say]);
  // Opening another document over unsaved writing asks first (#160); the
  // store holds the opening until the answer comes.
  const [replacing, setReplacing] = useState<((go: boolean) => void) | null>(null);
  useEffect(() => {
    // One question at a time: a later document takes the place of the one
    // still waiting for its answer, which is then not opened.
    let waiting: ((go: boolean) => void) | null = null;
    askBeforeReplacing(
      () =>
        new Promise<boolean>((resolve) => {
          waiting?.(false);
          waiting = resolve;
          setReplacing(() => resolve);
        }),
    );
    return () => askBeforeReplacing(null);
  }, [askBeforeReplacing]);
  const openFolder = useCallback(() => void pickFolder().then((p) => (p ? openPath(p) : undefined), failed), [openPath, failed]);
  const [samples, setSamples] = useState<Sample[]>([]);
  useEffect(() => {
    backend.samples?.().then(setSamples, () => setSamples([]));
  }, [backend]);
  const { starters, refresh: refreshStarters } = useStarters(backend);
  const usualStarter = starterFor(starters, expert ? workspace.template : undefined, prefs.template);
  const [choosingStarter, setChoosingStarter] = useState(false);
  const [savingTemplate, setSavingTemplate] = useState(false);
  const [openingPublished, setOpeningPublished] = useState(false);
  const createFrom = useCallback((starter: string) => void pickNewFolder('New document', 'Untitled').then((p) => (p ? createAt(p, starter) : undefined), failed), [createAt, failed]);
  const create = useCallback(() => createFrom(usualStarter), [createFrom, usualStarter]);
  const chooseStarter = useCallback(() => {
    refreshStarters();
    setChoosingStarter(true);
  }, [refreshStarters]);
  const saveTemplate = useCallback(
    async (name: string, description: string, replace: boolean, blank: boolean) => {
      // The template is copied from disk, so unsaved typing goes there first.
      if (!(await save())) throw new Error('The document could not be saved, so no template was made.');
      await backend.saveAsTemplate!(name, description, replace, blank);
      setSavingTemplate(false);
      refreshStarters();
      say(`Saved ${name} as a template. Choose it from New from template.`, 'success');
    },
    [backend, save, refreshStarters, say],
  );
  const [changingTemplate, setChangingTemplate] = useState(false);
  const changeTemplate = useCallback(() => {
    if (!doc) return say('Open the document that should have another template first.', 'neutral');
    refreshStarters();
    setChangingTemplate(true);
  }, [doc, say, refreshStarters]);
  /** The document whose old template the shell still has. The message that offers it soon goes. */
  const [templateOf, setTemplateOf] = useState<string | null>(null);
  const putTemplateBack = useCallback(
    () =>
      void replaceOnDisk(() => {
        setTemplateOf(null);
        return backend.putTemplateBack!();
      }).then((back) => {
        if (back) say('The document is back in the template it had.', 'success');
      }, failed),
    [backend, replaceOnDisk, say, failed],
  );
  const canPutBack = !!doc && doc.root === templateOf;
  const moveToTemplate = useCallback(
    async (id: string) => {
      const done = await replaceOnDisk(() => backend.changeTemplate!(id, prefs.author));
      if (!done) throw new Error('The document could not be saved, so its template was not changed.');
      setChangingTemplate(false);
      setTemplateOf(doc!.root);
      say(`This document is now in the template ${starters.find((s) => s.id === id)?.name ?? ''}.`, 'success', false, { label: 'Put it back', run: putTemplateBack });
    },
    [backend, doc, prefs.author, replaceOnDisk, say, starters, putTemplateBack],
  );
  const removeStarter = useCallback(
    (s: { id: string; name: string }) =>
      void backend.removeTemplate?.(s.id).then(() => {
        refreshStarters();
        say(`Removed the template ${s.name}.`, 'success');
      }, failed),
    [backend, refreshStarters, say, failed],
  );
  const templateFromWord = useMemo(
    () =>
      desktop && backend.templateFromWord
        ? async () => {
            const source = await pickWordTemplate();
            if (!source) return null;
            const made = await backend.templateFromWord!(source);
            refreshStarters();
            return made;
          }
        : undefined,
    [desktop, backend, refreshStarters],
  );
  const withSlots = useMemo(() => starters.filter((s) => s.slots), [starters]);
  const [importNotes, setImportNotes] = useState<{ from: string; notes: string[]; byHand: boolean } | null>(null);
  /** The window that makes real headings of those made by hand is to open (issue #528). */
  const [tidy, setTidy] = useState(false);
  /** A document that was dropped, or the path of one to open, while Quoin asks whether to import it (#187). */
  const [importing, setImporting] = useState<File | string | null>(null);
  const importFile = useCallback(async (given?: File | string) => {
    try {
      const source = given ?? (await pickImportFile());
      if (!source) return;
      const from = typeof source === 'string' ? (source.split(/[\\/]/).pop() ?? source) : source.name;
      // Nobody is asked where to keep what cannot come in (issue #584).
      if (typeof source === 'string' && !isParcel(from)) await checkImport(source);
      const path = await pickNewFolder(isParcel(from) ? `Where to keep ${from}` : `Make a document from ${from}`, from.replace(/\.[^.]+$/, ''));
      if (!path) return;
      const came = await importAt(path, source);
      if (!came) return;
      const byHand = came.byHand && !isParcel(from);
      if (came.notes.length > 0) setImportNotes({ from, notes: came.notes, byHand });
      else if (isParcel(from)) say(`This is your own copy of ${from}, in the folder you chose.`, 'success');
      else if (byHand) say(`Imported ${from}. Some of its headings or lists were made by hand, and Quoin can make real ones of them.`, 'success', false, { label: 'Tidy up', run: () => setTidy(true) });
      else say(`Imported ${from}. The original is unchanged.`, 'success');
    } catch (e) {
      failed(e);
    }
  }, [importAt, say, failed]);
  /** Opens what is there. A document sent as one file is unpacked first (issue #279). */
  const openAt = useCallback(
    async (path: string) => {
      if (isParcel(path)) return importFile(path);
      // People who come from Word look for their files in Open (issue #554).
      if (desktop && dropKind(path) === 'document') return setImporting(path);
      return openPath(path);
    },
    [importFile, openPath, desktop],
  );
  const open = useCallback(() => void pickDocument().then((p) => (p ? openAt(p) : undefined), failed), [openAt, failed]);
  const [sending, setSending] = useState(false);
  const send = useCallback(() => {
    if (!doc) say('Open the document to send first.', 'neutral');
    else setSending(true);
  }, [doc, say]);
  const sendChosen = useCallback(
    (chosen: ParcelWith) => {
      setSending(false);
      void pickSavePath('Send a copy as one file', `${doc?.name ?? 'Document'}.quoin`, [{ name: 'Quoin documents', extensions: ['quoin'] }]).then((p) => (p ? sendAs(p, chosen) : undefined), failed);
    },
    [doc, sendAs, failed],
  );
  const [reviewed, setReviewed] = useState<string | null>(null);
  const bringBack = useCallback(() => {
    if (!doc) say('Open the document that the Word file came from first.', 'neutral');
    else void pickReviewedFile().then(setReviewed, failed);
  }, [doc, say, failed]);
  // The shell's menu listener is set up once, so it reads these through refs.
  const usualStarterRef = useRef(usualStarter);
  const chooseStarterRef = useRef(chooseStarter);
  const changeTemplateRef = useRef(changeTemplate);
  const importRef = useRef(importFile);
  const bringBackRef = useRef(bringBack);
  const sendRef = useRef(send);
  const openAtRef = useRef(openAt);
  useEffect(() => {
    usualStarterRef.current = usualStarter;
    chooseStarterRef.current = chooseStarter;
    changeTemplateRef.current = changeTemplate;
    importRef.current = importFile;
    bringBackRef.current = bringBack;
    sendRef.current = send;
    openAtRef.current = openAt;
  }, [usualStarter, chooseStarter, changeTemplate, importFile, bringBack, send, openAt]);
  const saveCopy = useCallback(() => void pickNewFolder('Save a copy of the document', `${doc?.name ?? 'Untitled'} copy`).then((p) => (p ? saveAsAt(p) : undefined), failed), [doc, saveAsAt, failed]);
  /** Open, perhaps on a choice that was asked for by name. */
  const [exporting, setExporting] = useState<boolean | 'booklet' | 'labels'>(false);
  /** The pages last printed, exactly as they were drawn (issue #208). They stay until the next are: the dialog may still be reading them. */
  const [printing, setPrinting] = useState<Page[] | null>(null);
  const freePrinted = useRef(() => {});
  const setOut = useCallback((pages: Page[], free = () => {}) => {
    freePrinted.current();
    freePrinted.current = free;
    setPrinting(pages);
  }, []);
  /** What a mail merge has copies for, while it is asked which to print (issue #476). */
  const [printsCopies, setPrintsCopies] = useState<Copies | null>(null);
  const asksToPrint = useRef(false);
  const print = useCallback(async () => {
    if (asksToPrint.current) return;
    asksToPrint.current = true;
    const { pages, stopped } = await drawnPages().finally(() => (asksToPrint.current = false));
    const copies = stopped === null && pages.length > 0 ? await backend.copies?.find().catch(() => null) : null;
    if (stopped !== null) say(`Nothing was printed, because the pages are older than the writing. An error stops them being drawn: ${stopped}.`, 'danger');
    else if (pages.length === 0) say('There are no pages to print yet.', 'neutral');
    else if (copies && !copies.problem && copies.count > 1) setPrintsCopies(copies);
    else setOut([...pages]);
  }, [backend, drawnPages, say, setOut]);
  const printThis = useCallback(async () => {
    setPrintsCopies(null);
    setOut([...(await drawnPages()).pages]);
  }, [drawnPages, setOut]);
  const printAll = useCallback(
    async (drawn: (ready: number) => boolean) => {
      const all = await everyCopy(printsCopies!.count, drawn);
      setPrintsCopies(null);
      if (all) setOut(all.pages, all.free);
    },
    [everyCopy, printsCopies, setOut],
  );
  const askName = useCallback(() => {
    if (doc) setRenaming(true);
  }, [doc]);
  const showFolder = useCallback(() => {
    if (doc) void backend.showFolder?.().catch(failed);
  }, [backend, doc, failed]);
  const exportAsPdf = useCallback(() => {
    if (doc) setExporting(true);
  }, [doc]);
  const exportBooklet = useCallback(() => {
    if (doc) setExporting('booklet');
  }, [doc]);
  const exportLabels = useCallback(() => {
    if (doc) setExporting('labels');
  }, [doc]);
  const exportChosen = useCallback(
    (choice: ExportChoice) => {
      setExporting(false);
      if (!doc) return;
      const kind = choice.ext.toUpperCase();
      void pickSavePath(choice.format.kind === 'pdf' && choice.format.copies?.by ? 'Where to save the copies' : `Export ${choice.label}`, `${doc.name}${choice.format.kind === 'booklet' ? ' booklet' : choice.format.kind === 'labels' ? ' on sheets' : ''}.${choice.ext}`, [{ name: kind, extensions: [choice.ext] }]).then((p) => (p ? exportAs(p, choice.format) : undefined), failed);
    },
    [doc, exportAs, failed],
  );

  // Outside the shell the sample opens at once; inside, the recent list waits on the start page, and in Find anything.
  useEffect(() => {
    if (!desktop) void openPath('sample');
  }, [desktop, openPath]);
  useEffect(() => {
    if (desktop && (!doc || palette)) void recentDocuments().then(setRecent, () => setRecent([]));
  }, [desktop, doc, palette]);

  useEffect(() => {
    if (!desktop) return;
    let stop: (() => void) | undefined;
    let live = true;
    // Documents the system asked to open (a double-clicked file, a second launch) wait in the shell.
    // A window shows one document; the first opens here and any more in new windows' own queues.
    const openPending = () => void takePendingOpens().then((paths) => (paths[0] ? openAtRef.current(paths[0]) : undefined));
    openPending();
    void listenToShell({
      open: (path) => void openAtRef.current(path),
      create: (path) => void createAt(path, usualStarterRef.current),
      saveAs: (path) => void saveAsAt(path),
      pending: openPending,
      changed: (files) => void changedOnDisk(files),
      closeRequested: (quitting) => void saveQuietlyRef.current().then((saved) => (saved ? closeWindow(quitting) : setClosing(quitting))).catch(report(say)),
      menu: (action) => {
        if (action === 'undo' || action === 'redo' || action === 'select-all') runEditCommand(action);
        else if (action === 'new-from-template') chooseStarterRef.current();
        else if (action === 'change-template') changeTemplateRef.current();
        else if (action === 'open-published') setOpeningPublished(true);
        else if (action === 'import') void importRef.current();
        else if (action === 'reviewed') bringBackRef.current();
        else if (action === 'send') sendRef.current();
        else if (action === 'find') find();
        else if (action === 'guide') toggleGuideRef.current();
        else if (action === 'shortcuts') setShortcuts(true);
        else if (action === 'licences') setLicences(true);
        else if (action === 'rename') askName();
        else if (action === 'show-folder') showFolder();
        else if (action === 'updates') setUpdating(true);
        else if (action === 'preferences') setPreferences(true);
        else if (action === 'save') void save();
        else if (action === 'export-pdf') exportAsPdf();
        else if (action === 'print') void print();
        else if (action === 'versions') versionActions.current.toggleVersions();
        else if (action === 'save-version') {
          hintAfterClick('save-version');
          versionActions.current.askVersion();
        }
        // These menu items carry no accelerator (the page owns the keys), so
        // they came from a click: name the shortcut.
        else if (action === 'toggle-preview') {
          hintAfterClick('preview');
          toggle('preview');
        } else if (action === 'comments') commentActions.current();
        else if (action === 'focus') {
          hintAfterClick('focus');
          setFocus((f) => !f);
        } else if (action === 'zoom-in') {
          hintAfterClick('zoom-in');
          zoomBy(1);
        } else if (action === 'zoom-out') {
          hintAfterClick('zoom-out');
          zoomBy(-1);
        } else if (action === 'zoom-reset') {
          hintAfterClick('zoom-reset');
          zoomBack();
        }
      },
    }).then((s) => {
      if (live) stop = s;
      else s();
    });
    return () => {
      live = false;
      stop?.();
    };
  }, [desktop, createAt, saveAsAt, save, exportAsPdf, print, zoomBy, zoomBack, changedOnDisk, toggle, askName, showFolder]);

  /** Shows a panel where it last sat, if it is hidden. */
  const showPanel = useCallback(
    (panel: PanelId) => {
      if (workspace.layout[panel] === 'hidden') workspace.toggle(panel);
    },
    [workspace],
  );

  const drops = useRef<TakeFiles | null>(null);
  const onDropFiles = useCallback(
    (data: DataTransfer, at: number | null) => {
      const { files, folder } = filesIn(data);
      const kinds = files.map((f) => dropKind(f.name));
      const document = files.find((_, i) => kinds[i] === 'document');
      if (document && desktop) {
        const left = files.filter((f) => f !== document).map((f) => f.name);
        if (left.length > 0 || folder) say(`Quoin imports one document at a time, so it left out ${left.length > 0 ? new Intl.ListFormat('en-GB').format(left) : 'the folder'}.`, 'neutral');
        return setImporting(document);
      }
      if (folder || kinds.includes('typst')) return say('Quoin cannot tell where a dropped document is kept. Choose Open in the File menu to open it.', 'neutral');
      const known = files.filter((_, i) => kinds[i] && kinds[i] !== 'document');
      if (known.length === 0) return say(`Quoin cannot use ${files[0]?.name ?? 'that'}. ${CAN_DROP}`, 'neutral');
      if (!drops.current) return say('Open or start a document first, then drop it on the writing.', 'neutral');
      const other = files.find((_, i) => !kinds[i]);
      if (other) say(`Quoin cannot use ${other.name}. ${CAN_DROP}`, 'neutral');
      drops.current(known, at);
    },
    [desktop, say],
  );

  useEffect(() => {
    if (!desktop || !/Linux/.test(navigator.userAgent)) return;
    const forget = takeShellDrops();
    let live = true;
    let stop: (() => void) | undefined;
    void listenForDrops((drop, read) => {
      if (drop.link) say('Quoin cannot take a dragged link on Linux. Copy its address and paste it instead.', 'neutral');
      else void landShellDrop(drop, read).catch(failed);
    }).then((s) => (live ? (stop = s) : s()), failed);
    return () => {
      live = false;
      stop?.();
      forget();
    };
  }, [desktop, failed, say]);

  // A file or link dropped where nothing takes it would replace the whole
  // window. A link may still go into a text field, which takes its address.
  useEffect(() => {
    const stay = (e: DragEvent) => {
      const types = e.dataTransfer?.types ?? [];
      // A question on screen is answered first.
      if (hasFiles(e.dataTransfer) && !e.defaultPrevented && !document.querySelector('[role="dialog"]')) {
        e.preventDefault();
        if (e.type === 'drop') onDropFiles(e.dataTransfer, null);
        else e.dataTransfer.dropEffect = 'copy';
        return;
      }
      const field = e.target instanceof Element && e.target.closest('input, textarea, [contenteditable="true"]');
      if (e.dataTransfer && !e.defaultPrevented && (types.includes('Files') || (types.includes('text/uri-list') && !field))) {
        e.preventDefault();
        e.dataTransfer.dropEffect = 'none';
      }
    };
    window.addEventListener('dragover', stay);
    window.addEventListener('drop', stay);
    return () => {
      window.removeEventListener('dragover', stay);
      window.removeEventListener('drop', stay);
    };
  }, [onDropFiles]);

  useEffect(watchParts, []);

  // Shortcut tips and anything else outside React follow the preset's keys.
  useEffect(() => setActiveShortcuts(workspace.shortcuts), [workspace.shortcuts]);

  // In-page shortcuts. In the desktop app the menus own Save, Export,
  // Preferences and Shortcuts, so those keys are left to them (see below
  // for Windows).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing) return;
      const keys = workspace.shortcuts;
      const take = (command: ShortcutCommand, run: () => void) => {
        if (!matches(e, keys[command])) return false;
        e.preventDefault();
        learnt(command);
        run();
        return true;
      };
      // The menus own these in the desktop app.
      void (
        take('focus', () => setFocus((f) => !f)) ||
        take('next-part', () => goToPart(false)) ||
        take('previous-part', () => goToPart(true)) ||
        take('find', find) ||
        take('zoom-in', () => zoomBy(1)) ||
        take('zoom-out', () => zoomBy(-1)) ||
        take('zoom-reset', zoomBack) ||
        take('preview', () => toggle('preview')) ||
        (desktop && take('save-version', () => versionActions.current.askVersion())) ||
        (!desktop && (take('save', () => void save()) || take('preferences', () => setPreferences(true)) || take('guide', toggleGuide) || take('shortcuts', () => setShortcuts(true))))
      );
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [desktop, save, zoomBy, zoomBack, find, toggle, toggleGuide, workspace.shortcuts]);

  // The web view's own menu and keys are a browser's: Refresh would put
  // unsaved writing at risk, and Back leads nowhere (#274). Its menu stays
  // where there are words to cut, copy or paste.
  useEffect(() => {
    if (!desktop) return;
    const onMenu = (e: MouseEvent) => {
      const words = e.target instanceof Element && e.target.closest('input, textarea, [contenteditable="true"]') !== null;
      if (!words && !getSelection()?.toString()) e.preventDefault();
    };
    const onKey = (e: KeyboardEvent) => {
      if (['F5', 'F7'].includes(e.key) || ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'r')) e.preventDefault();
    };
    window.addEventListener('contextmenu', onMenu);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('contextmenu', onMenu);
      window.removeEventListener('keydown', onKey);
    };
  }, [desktop]);

  // On Windows the menus never hear their own keys while the page has the
  // keyboard, so the page passes them on (issue #177). It takes them before
  // anything in the page does, as a menu would: Ctrl+/ would otherwise turn
  // a line of Typst into a comment as well.
  useEffect(() => {
    if (!desktop || !isWindows) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing || (e.target instanceof Element && e.target.closest('[data-hears-keys]'))) return;
      const key = MENU_KEYS.find((k) => matches(e, k.chord));
      if (!key) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return;
      if (key.command) learnt(key.command);
      void pressMenuKey(key.item).catch(failed);
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [desktop, failed]);

  const actions = useMemo<Command[]>(() => {
    const all: Command[] = [];
    if (desktop) {
      all.push(
        { id: 'new', group: 'Actions', title: 'New document…', icon: 'plus', words: 'create blank', run: create },
        { id: 'new-from-template', group: 'Actions', title: 'New document from a template…', icon: 'plus', words: 'create starter gallery word letterhead organisation brand blank', run: chooseStarter },
        ...starters.filter((s) => s.id !== 'plain').map((s): Command => ({ id: `new-from-${s.id}`, group: 'Actions', title: `Start from ${s.name}…`, icon: 'plus', words: `new document template ${s.own ? s.description : (STARTER_WORDS[s.id] ?? '')}`, run: () => createFrom(s.id) })),
        { id: 'open', group: 'Actions', title: expert ? 'Open a Typst file…' : 'Open a file…', icon: 'open', words: 'load', run: open },
        { id: 'open-folder', group: 'Actions', title: 'Open a document folder…', icon: 'open', words: 'load directory', run: openFolder },
        ...(backend.publishing ? [{ id: 'open-published', group: 'Actions', title: 'Open a published document…', icon: 'open' as const, words: 'address clone git repository shared folder join colleague', run: () => setOpeningPublished(true) }] : []),
        { id: 'import', group: 'Actions', title: 'Import a document…', icon: 'import', words: 'open word docx doc libreoffice openoffice odt rtf rich text wordpad textedit google docs markdown md latex tex quarto obsidian html web page notion confluence jupyter convert bring in', run: () => void importFile() },
        { id: 'window', group: 'Actions', title: 'New window', icon: 'plus', run: () => void newWindow().catch(failed) },
      );
    }
    if (doc) {
      all.push({ id: 'save', group: 'Actions', title: 'Save', icon: 'save', run: () => void save() });
      if (canVersion) {
        all.push(
          { id: 'save-version', group: 'Actions', title: 'Save a version…', icon: 'history', words: 'history git commit snapshot keep', run: askVersion },
          { id: 'versions', group: 'Actions', title: versionsShown ? 'Hide the versions' : 'Show the versions', icon: 'history', words: 'previous version history git log go back get back lost work deleted recover restore backup undo older publish push share remote compare two documents diff redline tracked changes changed different recover restore earlier', run: toggleVersions },
        );
      }
      if (desktop) {
        all.push(
          { id: 'save-as', group: 'Actions', title: 'Save a copy…', icon: 'save', words: 'save as duplicate another name copy of this document new from this one reuse', run: saveCopy },
          { id: 'rename', group: 'Actions', title: 'Rename the document…', icon: 'save', words: 'another name file folder call title change', run: askName },
          { id: 'show-folder', group: 'Actions', title: 'Open the document’s folder', icon: 'open', words: 'delete document remove show in explorer finder files delete move the document where is it saved location path reveal find on disk', run: showFolder },
          { id: 'save-template', group: 'Actions', title: 'Save as template…', icon: 'save', words: 'starter reuse keep', run: () => setSavingTemplate(true) },
          { id: 'change-template', group: 'Actions', title: 'Change the template…', icon: 'page', words: 'another different look style switch convert letterhead brand organisation report article letter briefing', run: changeTemplate },
          ...(canPutBack ? [{ id: 'template-back', group: 'Actions', title: 'Put the old template back', icon: 'page' as const, words: 'undo change look revert before', run: putTemplateBack }] : []),
          { id: 'export', group: 'Actions', title: 'Export…', icon: 'export', words: 'save as pdf convert turn into word docx google docs latex tex epub ebook html web page website powerpoint pptx slides png svg picture archive accessible smaller file compress shrink pictures email', run: exportAsPdf },
          ...(backend.parcel ? [{ id: 'send', group: 'Actions', title: 'Send a copy as one file…', icon: 'export' as const, words: 'email share zip pack quoin colleague someone', run: send }] : []),
          { id: 'reviewed', group: 'Actions', title: 'Bring back a reviewed Word file…', icon: 'import', words: 'tracked changes comments docx track accept reject review merge', run: bringBack },
          { id: 'print', group: 'Actions', title: 'Print…', icon: 'page', words: 'paper printer printing double sided two sided both sides some pages only range colour color black and white', run: () => void print() },
          { id: 'booklet', group: 'Actions', title: 'Print as a booklet to fold…', icon: 'page', words: 'leaflet brochure pamphlet programme order of service zine two pages per sheet half fold imposition a5', run: exportBooklet },
          { id: 'labels', group: 'Actions', title: 'Print labels or cards on sheets…', icon: 'page', words: 'address label sticker name badge business card place card several copies on one page sheet', run: exportLabels },
        );
      }
      const comments = workspace.layout.comments !== 'hidden' && !leavePages;
      all.push({ id: 'panel-comments', group: 'Actions', title: comments ? 'Hide the comments' : 'Show the comments', icon: 'text', words: 'panel remarks notes review feedback replies reply resolve delete', run: toggleComments });
      if (desktop) all.push({ id: 'check', group: 'Actions', title: checkShown ? 'Hide the accessibility check' : 'Check accessibility', icon: 'check', words: 'accessible screen reader alt text headings wcag pdf ua a11y', run: () => toggle('check') });
      all.push({ id: 'preview', group: 'Actions', title: preview ? 'Hide the pages' : 'Show the pages', icon: 'page', words: 'page preview print layout split screen side by side', run: () => toggle('preview') });
    }
    if (doc) {
      all.push(
        { id: 'zoom-in', group: 'Actions', title: 'Zoom in', icon: 'page', words: 'bigger larger magnify low sight', run: () => zoomBy(1) },
        { id: 'zoom-out', group: 'Actions', title: 'Zoom out', icon: 'page', words: 'smaller', run: () => zoomBy(-1) },
        { id: 'zoom-reset', group: 'Actions', title: preview ? 'Fit the page to the pane' : 'The writing at its usual size', icon: 'page', words: 'zoom reset width 100% normal', run: zoomBack },
      );
    }
    if (doc && expert) {
      const { presets, current, layout, changed, choose, move, saveAsPreset } = workspace;
      for (const p of presets) {
        if (p.id !== current.id) all.push({ id: `preset-${p.id}`, group: 'Workspace', title: `Use the ${p.name} workspace`, icon: 'chevron', words: 'preset layout panels', run: () => choose(p.id) });
      }
      for (const panel of PANELS) {
        if (panel.id === 'preview' || panel.id === 'comments' || panel.id === 'versions' || panel.id === 'check') continue; // have their own commands above
        if (panel.id === 'template' && !doc.files.includes(LOOK_FILE)) continue;
        const shown = layout[panel.id] !== 'hidden';
        all.push({ id: `panel-${panel.id}`, group: 'Workspace', title: `${shown ? 'Hide' : 'Show'} the ${panel.title.toLowerCase()}`, icon: 'chevron', words: 'panel', run: () => toggle(panel.id) });
      }
      for (const panel of PANELS) {
        if (layout[panel.id] === 'hidden' || panel.docks.length < 2 || (panel.id === 'versions' && !canVersion)) continue;
        const side = layout[panel.id] === 'start' ? 'right' : 'left';
        all.push({ id: `move-${panel.id}`, group: 'Workspace', title: `Move the ${panel.title.toLowerCase()} to the ${side}`, icon: 'chevron', words: 'panel dock side', run: () => move(panel.id) });
      }
      all.push({
        id: 'preset-save',
        group: 'Workspace',
        title: 'Save this layout as a workspace preset',
        detail: changed ? `${current.name} has unsaved changes` : undefined,
        icon: 'save',
        words: 'preset layout keep',
        run: () => say(`Saved as ${saveAsPreset().name}. Rename it in Preferences.`, 'success'),
      });
    }
    all.push({ id: 'focus', group: 'Actions', title: focus ? 'Leave focus view' : 'Focus view', icon: 'text', words: 'full screen fullscreen distraction free focus mode typewriter quiet zen hide panels', run: () => setFocus((f) => !f) });
    all.push(
      { id: 'preferences', group: 'Actions', title: 'Preferences…', icon: 'chevron', words: 'settings options basic expert mode font page language turn off stop switch spelling spell check checker grammar dictionary autosave save by itself ai assistant connect mcp workspace', run: () => setPreferences(true) },
      ...(backend.spelling ? [{ id: 'spelling', group: 'Actions', title: 'Choose how spelling is checked…', icon: 'chevron' as const, words: 'spell check checker dictionary british american english turn on off stop red lines underline preferences', run: () => setPreferences('spelling') }] : []),
      ...(backend.grammar ? [{ id: 'grammar', group: 'Actions', title: 'Choose how grammar is checked…', icon: 'chevron' as const, words: 'grammar check checker languagetool proofread turn on off stop two lines underline preferences', run: () => setPreferences('grammar') }] : []),
      { id: 'swaps', group: 'Actions', title: 'Put words right as you type…', icon: 'chevron', words: 'replace autocorrect turn off stop auto correct autotext text expander abbreviation abbreviations shorthand typo typos mistype expand short for replacement', run: () => setPreferences('swaps') },
      { id: 'guide', group: 'Actions', title: 'Open the guide', icon: 'info', words: 'help tutorial getting started learn how to manual instructions handbook documentation docs support faq question introduction beginner first steps explain what is new user', run: () => openGuide() },
      { id: 'shortcuts', group: 'Actions', title: 'Show keyboard shortcuts', icon: 'chevron', words: 'keys help keyboard hotkeys how do i', run: () => setShortcuts(true) },
    );
    if (desktop) {
      all.push(
        { id: 'updates', group: 'Actions', title: 'Check for updates…', icon: 'chevron', words: 'new version upgrade about', run: () => setUpdating(true) },
        { id: 'licences', group: 'Actions', title: 'Licences', icon: 'chevron', words: 'about legal open source copyright agpl', run: () => setLicences(true) },
      );
    }
    // As the start page lists them, but not the one that is open.
    for (const p of recent) {
      if (doc && p.startsWith(doc.root) && /[\\/]/.test(p[doc.root.length] ?? '/')) continue;
      all.push({ id: `recent-${p}`, group: 'Actions', title: `Open ${p.split(/[\\/]/).pop()} again`, detail: p, icon: 'open', words: 'recent recently last document file', run: () => void openPath(p) });
    }
    for (const s of samples) all.push({ id: `sample-${s.id}`, group: 'Actions', title: `Open the sample ${s.name}`, detail: s.description, icon: 'text', words: 'example try demo', run: () => void openSample(s.id) });
    return all.map((c) => ({ ...c, keys: keysFor(c.id, desktop, workspace.shortcuts) }));
  }, [desktop, openGuide, doc, canVersion, versionsShown, askVersion, toggleVersions, toggleComments, leavePages, checkShown, preview, expert, workspace, toggle, say, focus, zoomBy, zoomBack, askName, showFolder, create, chooseStarter, changeTemplate, canPutBack, putTemplateBack, open, openFolder, importFile, bringBack, send, backend, saveCopy, exportAsPdf, exportBooklet, exportLabels, print, save, failed, samples, openSample, recent, openPath, starters, createFrom]);

  return (
    <>
      <Shell workspace={doc ? workspace : undefined} focus={focus} onLeaveFocus={() => setFocus(false)} onPalette={() => setPalette(true)} onNew={desktop ? create : undefined} onOpen={desktop ? open : undefined} guide={guide.shown && <GuidePanel guide={guide} />} onGuide={openGuide} onShortcuts={() => setShortcuts(true)} onPreferences={() => setPreferences(true)}>
        {doc ? (
          <Paused on={changing}>
            <DocumentView key={doc.root} tools={writingTools} onPages={setLeavePages} reviewed={reviewed} onReviewed={() => setReviewed(null)} tidy={tidy} onTidy={() => setTidy(false)} onDropFiles={onDropFiles} drops={drops} onTogglePreview={() => toggle('preview')} onToggleSlots={() => toggle('slots')} onToggleTemplate={() => toggle('template')} onToggleCheck={() => toggle('check')} onCloseComments={() => toggle('comments')} onSaveTemplate={desktop ? () => setSavingTemplate(true) : undefined} onChangeTemplate={desktop ? changeTemplate : undefined} onPutTemplateBack={canPutBack ? putTemplateBack : undefined} layout={workspace.layout} shortcuts={workspace.shortcuts} toolbar={workspace.toolbar} snippets={workspace.snippets} showPanel={showPanel} zoom={zoom} onFit={onFit} onExport={exportAsPdf} canExport={desktop} versions={canVersion ? { state: versions, asked: versionAsked, shown: versionsShown, onToggle: toggleVersions } : undefined} />
          </Paused>
        ) : (
          <Start expert={expert} loading={loading} recent={recent} onNew={create} onTemplate={desktop ? chooseStarter : undefined} onOpen={open} onOpenFolder={openFolder} onOpenPublished={desktop && backend.publishing ? () => setOpeningPublished(true) : undefined} onImport={desktop ? () => void importFile() : undefined} onRecent={(p) => void openPath(p)} samples={samples} onSample={(id) => void openSample(id)} />
        )}
      </Shell>
      <CommandPalette tools={writingTools} open={palette} onOpenChange={setPalette} actions={actions} pinned={workspace.pinned} onGuide={openGuide} />
      <ShortcutsDialog open={shortcuts} onOpenChange={setShortcuts} groups={shortcutGroups(desktop, workspace.shortcuts)} />
      <LicencesDialog open={licences} onClose={() => setLicences(false)} />
      <RenameDialog open={renaming && doc !== null} name={doc?.name ?? ''} rename={rename} onClose={() => setRenaming(false)} />
      <UpdateDialog open={updating} onClose={() => setUpdating(false)} />
      <PreferencesDialog open={preferences !== false} at={typeof preferences === 'string' ? preferences : undefined} onOpenChange={setPreferences} workspace={workspace} starters={starters} />
      <StarterDialog
        open={choosingStarter}
        picture={backend.starterPicture}
        starters={starters}
        initial={usualStarter}
        onClose={() => setChoosingStarter(false)}
        onChoose={(id) => {
          setChoosingStarter(false);
          createFrom(id);
        }}
        onRemove={removeStarter}
        onFromWord={templateFromWord}
      />
      <StarterDialog
        open={changingTemplate}
        picture={backend.starterPicture}
        starters={withSlots}
        initial="report"
        onClose={() => setChangingTemplate(false)}
        onChoose={() => {}}
        onChange={moveToTemplate}
        onFromWord={templateFromWord}
      />
      <SaveTemplateDialog open={savingTemplate} starters={starters} slots={doc?.files.includes('template/typst.toml')} onClose={() => setSavingTemplate(false)} onSave={saveTemplate} />
      <OpenPublished open={openingPublished} onClose={() => setOpeningPublished(false)} pickFolder={(name) => pickNewFolder('Where to keep the document', name)} />
      <PrintCopiesDialog
        copies={printsCopies}
        onThis={() => void printThis()}
        onAll={printAll}
        onPdf={() => {
          setPrintsCopies(null);
          exportChosen({ ...EXPORT_CHOICES[0]!, format: { kind: 'pdf', copies: { by: null } } });
        }}
        onClose={() => setPrintsCopies(null)}
      />
      {printing && <PrintPages pages={printing} onReady={(width, height) => void printPages(width, height).catch(failed)} />}
      <ImportDropped
        name={typeof importing === 'string' ? (importing.split(/[\\/]/).pop() ?? importing) : (importing?.name ?? null)}
        dropped={typeof importing !== 'string'}
        onClose={() => setImporting(null)}
        onImport={() => {
          setImporting(null);
          if (importing) void importFile(importing);
        }}
      />
      <ImportNotes imported={importNotes} onClose={() => setImportNotes(null)} onTidy={() => setTidy(true)} />
      {!expert && <VersionsDialog open={versionsShown} onClose={() => setVersionsOpen(false)} state={versions} asked={versionAsked} />}
      <ExportDialog open={exporting !== false} start={typeof exporting === 'string' ? exporting : undefined} onClose={() => setExporting(false)} onChoose={exportChosen} expert={expert} preset={workspace.exporting} page={pages[0]} findings={findings?.length ?? 0} remarks={remarks} copies={backend.copies?.find} heavy={backend.heavyPictures} onCheck={() => {
        setExporting(false);
        if (!checkShown) toggle('check');
      }} />
      {backend.parcel && <SendDialog open={sending} contents={parcelContents} remarks={remarks} onClose={() => setSending(false)} onChoose={sendChosen} />}
      <CloseAsk
        quitting={closing}
        files={unsaved.map(nameOf)}
        onSave={save}
        onAnswer={(close) => {
          const quit = closing === true;
          setClosing(null);
          if (close) void closeWindow(quit).catch(report(say));
        }}
      />
      <CloseAsk
        quitting={replacing ? false : null}
        replacing
        files={unsaved.map(nameOf)}
        onSave={save}
        onAnswer={(go) => {
          replacing?.(go);
          setReplacing(null);
        }}
      />
      <BringBack />
      <NotSavedAsk />
      <KeptDifference />
      <FirstOpen />
      <Toasts hidden={focus} />
    </>
  );
}

/** Holds the document still while another takes its place, then gives the cursor back if this one stays. */
function Paused({ on, children }: { on: boolean; children: ReactNode }) {
  const was = useRef<Element | null>(null);
  useLayoutEffect(() => {
    if (on) was.current = document.activeElement;
    else if (was.current instanceof HTMLElement && was.current.isConnected && document.activeElement === document.body) was.current.focus();
  }, [on]);
  return (
    <div inert={on} className="contents">
      {children}
    </div>
  );
}

/** What a window shows before a document is open. */
function Start({ expert, loading, recent, samples, onNew, onTemplate, onOpen, onOpenFolder, onOpenPublished, onImport, onRecent, onSample }: { expert: boolean; loading: boolean; recent: string[]; samples: Sample[]; onNew: () => void; onTemplate?: () => void; onOpen: () => void; onOpenFolder: () => void; onOpenPublished?: () => void; onImport?: () => void; onRecent: (path: string) => void; onSample: (id: string) => void }) {
  /** Basic starts with the ways most people want (#299). */
  const [more, setMore] = useState(false);
  const folder = (
    <Button onClick={onOpenFolder} autoFocus={more}>
      <Icon name="open" />
      Open folder
    </Button>
  );
  return (
    <div data-part="start" className="flex min-h-0 flex-1 flex-col items-start gap-8 overflow-y-auto px-10 py-12">
      <div className="flex flex-col gap-2">
        <QuoinMark className="size-10" />
        <h1 className="text-3xl font-semibold tracking-tight">Write, and see the pages as you go</h1>
        <p className="max-w-prose text-muted">
          {expert
            ? 'A Quoin document is a folder of plain Typst text. Make a new one, or open a folder or a .typ file you already have.'
            : 'A Quoin document is a folder: your writing, with its pictures and other files beside it. Make a new one, or open one you already have.'}
        </p>
      </div>
      <div className="flex flex-wrap gap-2" aria-busy={loading || undefined}>
        <Button variant="primary" onClick={onNew}>
          <Icon name="plus" />
          New document
        </Button>
        {onTemplate && (
          <Button onClick={onTemplate}>
            <Icon name="plus" />
            From a template
          </Button>
        )}
        {expert && folder}
        <Button onClick={onOpen}>
          <Icon name={expert ? 'text' : 'open'} />
          {expert ? 'Open a .typ file' : 'Open'}
        </Button>
        {!expert && !more && (
          <Button variant="quiet" onClick={() => setMore(true)}>
            More ways to start
          </Button>
        )}
        {!expert && more && folder}
        {(expert || more) && onOpenPublished && (
          <Button onClick={onOpenPublished}>
            <Icon name="open" />
            Open published
          </Button>
        )}
        {(expert || more) && onImport && (
          <Button onClick={onImport}>
            <Icon name="import" />
            Import
          </Button>
        )}
      </div>
      {recent.length > 0 && (
        <section aria-labelledby="recent-heading" className="flex w-full max-w-2xl flex-col gap-2">
          <h2 id="recent-heading" className="text-xs font-semibold tracking-wide text-muted uppercase">
            Recent
          </h2>
          <ul className="flex flex-col gap-0.5">
            {recent.map((p) => (
              <li key={p}>
                <button type="button" onClick={() => onRecent(p)} className="flex min-h-control w-full items-center gap-2.5 rounded-md px-2.5 text-left text-sm hover:bg-sunken">
                  <Icon name="open" className="text-muted" />
                  <span className="font-medium">{p.split(/[\\/]/).pop()}</span>
                  <span className="truncate text-muted">{p}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {samples.length > 0 && (
        <section aria-labelledby="samples-heading" className="flex w-full max-w-2xl flex-col gap-2">
          <h2 id="samples-heading" className="text-xs font-semibold tracking-wide text-muted uppercase">
            Samples
          </h2>
          <p className="px-2.5 text-sm text-muted">Finished documents to look round and change. Opening one puts your own copy in Quoin samples, in your Documents folder.</p>
          <ul className="flex flex-col gap-0.5">
            {samples.map((s) => (
              <li key={s.id}>
                <button type="button" onClick={() => onSample(s.id)} className="flex min-h-control w-full items-start gap-2.5 rounded-md px-2.5 py-1.5 text-left text-sm hover:bg-sunken">
                  <Icon name="text" className="mt-0.5 shrink-0 text-muted" />
                  <span className="flex flex-col">
                    <span className="font-medium">{s.name}</span>
                    <span className="text-muted">{s.description}</span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}

export function App({ backend }: { backend?: Backend }) {
  const chosen = useMemo(() => backend ?? (inDesktop() ? desktopBackend : sampleBackend()), [backend]);
  return (
    <StoreProvider backend={chosen}>
      <Window />
    </StoreProvider>
  );
}
