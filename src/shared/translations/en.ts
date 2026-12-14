/**
 * Source of truth for i18n keys: every other locale is typed `: TranslationKeys`, so a
 * missing or extra key fails `tsc`. Native menu labels live in Rust (`locale.rs`).
 */
const en = {
  nav: {
    settings: 'Settings',
  },
  settings: {
    title: 'Settings',
    close: 'Close settings',
    language: {
      label: 'Language',
      system: 'Same as the system',
    },
    theme: {
      label: 'Theme',
      system: 'Same as the system',
      light: 'Light',
      dark: 'Dark',
    },
    port: {
      label: 'Port',
      hint: 'The TCP port the POS sends jobs to. Network printers use 9100.',
      apply: 'Apply',
    },
    bind: {
      label: 'Who can print',
      lan: 'Any device on the network',
      local: 'Only this computer',
    },
    paper: {
      label: 'Paper width',
      mm80: '80 mm (48 columns)',
      mm58: '58 mm (32 columns)',
      hint: 'Applies to new receipts.',
    },
    zoom: {
      label: 'Paper zoom',
      hint: '%{in} to zoom in, %{out} to zoom out, %{reset} for 100%.',
    },
    codePage: {
      label: 'Default code page',
      hint: 'Used until the POS selects one with ESC t.',
    },
    codePages: {
      cp437: 'CP437 · USA, standard Europe',
      cp850: 'CP850 · Multilingual Latin 1',
      cp860: 'CP860 · Portuguese',
      cp863: 'CP863 · Canadian French',
      cp865: 'CP865 · Nordic',
      wpc1252: 'WPC1252 · Windows Latin 1',
      cp866: 'CP866 · Cyrillic',
      cp852: 'CP852 · Latin 2',
      gbk: 'GBK · Simplified Chinese',
      cp858: 'CP858 · Latin 1 with €',
    },
    push: {
      label: 'Receipt notifications',
      off: 'Off',
      wecom: 'WeCom group bot',
      feishu: 'Feishu group bot',
      url: 'Push URL',
      hint: 'After applying, completed receipt text (including test receipts) goes to this destination and may include customer data. The URL is stored locally in plain text.',
      test: 'Send test',
      working: 'Working…',
      saved: 'Notification settings saved.',
      sent: 'Test sent.',
      pending: 'Apply to save changes.',
    },
    printer: 'Local receipt printer',
    selectPrinter: 'Select a printer',
    printerHint:
      'Choose an installed ESC/POS printer matching the paper width.',
    orders: 'Open order CSV folder',
    ordersHint:
      'Completed orders including test prints are saved daily. Clearing the list keeps the files.',
    sound: {
      label: 'Sound',
      printing: 'Printing sound and beep',
    },
    about: {
      madeBy: 'Made by %{author}',
      source: 'Source code on GitHub (opens in your browser)',
    },
    errors: {
      push: 'Use the URL format shown above. For Bark, include only the device key after the host.',
      pushFailed:
        'Delivery failed. Check your connection, URL and bot security settings.',
      port: 'Use a port from 1 to 65535.',
      codePage: 'This code page is not supported.',
      zoom: 'Pick one of the listed zoom levels.',
      save: "Couldn't save the settings.",
    },
  },
  errors: {
    unexpected: 'Something went wrong. Try again.',
  },
  connection: {
    lan: 'Point your POS at',
    local: 'Only this computer can print, at',
    offline: 'No network found. This computer can print at',
    copy: 'Copy',
    copied: 'Copied',
  },
  inspect: {
    show: 'Show commands',
    hide: 'Hide commands',
    loading: 'Reading…',
    offset: 'Offset',
    command: 'Command',
    meaning: 'What it does',
    bytes: 'Bytes',
    truncated: 'Showing the first %{count} commands.',
    kinds: {
      text: 'Text',
      line_feed: 'Print and line feed',
      carriage_return: 'Carriage return',
      tab: 'Horizontal tab',
      initialize: 'Initialize printer',
      print_mode: 'Print mode',
      emphasis_on: 'Bold on',
      emphasis_off: 'Bold off',
      underline: 'Underline',
      align_left: 'Align left',
      align_center: 'Align center',
      align_right: 'Align right',
      font: 'Font',
      char_size: 'Character size',
      reverse_on: 'Reverse on',
      reverse_off: 'Reverse off',
      code_table: 'Code page',
      code_table_unsupported: 'Unsupported code page',
      char_spacing: 'Character spacing (dots)',
      line_spacing_default: 'Default line spacing',
      line_spacing: 'Line spacing (dots)',
      feed_dots: 'Print and feed (dots)',
      feed_lines: 'Print and feed (lines)',
      left_margin: 'Left margin (dots)',
      area_width: 'Print area width (dots)',
      absolute_position: 'Absolute position (dots)',
      relative_position: 'Relative position (dots)',
      tab_stops: 'Tab stops (columns)',
      cut_full: 'Full cut',
      cut_partial: 'Partial cut',
      drawer: 'Open cash drawer',
      beep: 'Beep',
      status_realtime: 'Real-time status request',
      status: 'Status request',
      printer_id: 'Printer ID request',
      raster: 'Raster image',
      bit_image: 'Column image',
      graphics_store: 'Store graphics',
      graphics_print: 'Print graphics',
      barcode_height: 'Barcode height (dots)',
      barcode_width: 'Barcode module width',
      hri_position: 'Barcode text position',
      hri_font: 'Barcode text font',
      barcode: 'Barcode',
      qr_size: 'QR module size',
      qr_level: 'QR error correction',
      qr_store: 'Store QR data',
      qr_print: 'Print QR',
      ignored: 'Not emulated (skipped)',
      unknown: 'Unknown command',
    },
  },
  update: {
    available: 'Version %{version} is available.',
    install: 'Restart and update',
    installing: 'Updating…',
    download: 'Download',
    later: 'Later',
    errors: {
      install:
        "Couldn't install the update. Try again later, or download it from the release page.",
    },
  },
  testReceipt: {
    print: 'Print test receipt',
    errors: {
      notListening: 'The emulator is not listening yet.',
      send: "Couldn't send the test receipt.",
    },
  },
  listener: {
    starting: 'Starting…',
    failed: {
      port_in_use: 'Port %{port} is in use',
      permission_denied: 'Port %{port} is blocked',
      other: "Can't open port %{port}",
    },
    hint: {
      port_in_use:
        'Another app is using this port. Close it and the emulator starts on its own, or pick another port in Settings.',
      permission_denied:
        "The system doesn't allow this port. Pick another one in Settings; the emulator keeps trying.",
      other:
        'The emulator keeps trying. You can also pick another port in Settings.',
    },
  },
  receipts: {
    print: 'Print',
    spooling: 'Sending…',

    title: 'Receipts',
    newOne: 'New receipt',
    newMany: '%{count} new receipts',
    empty: 'Waiting for receipts',
    emptyHint: 'Send ESC/POS jobs to %{address}.',
    drawer: 'Drawer opened',
    beeps: 'Beep ×%{count}',
    unavailable: 'No longer in memory',
    tooTall: 'The rest of this receipt is too tall to show.',
    printed: 'Receipt printed at %{time}',
    clear: 'Clear receipts',
    clearTitle: 'Clear all receipts?',
    clearBody:
      "They are removed from the list and from memory. This can't be undone.",
    clearConfirm: 'Clear',
    cancel: 'Cancel',
    copyText: 'Copy text',
    copied: 'Copied',
    export: 'Save raw bytes (.bin)',
    exported: 'Saved to Downloads',
    errors: {
      printer:
        'Printing failed. Check the printer, paper width and connection.',
      choosePrinter: 'Choose a receipt printer in Settings first.',
      archive:
        'Could not access order files. Check folder permissions and free space.',

      gone: 'This receipt is no longer in memory.',
      export: "Couldn't save the file.",
      copy: "Couldn't copy the text.",
    },
    state: {
      printing: 'Printing…',
      done: 'Printed',
      idle_timeout: 'Timed out',
      too_large: 'Too large',
      connection_error: 'Connection lost',
    },
  },
};

export type TranslationKeys = typeof en;

export default en;
