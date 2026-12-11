#!/usr/bin/env python3
"""Capture of a native dictionary's page with the Delete… row, on pw6 portrait.

Run `cargo build` first. Output and disposable state stay under
SIM_OUT_ROOT (run with SIM_OUT_ROOT=/tmp/issue50 to keep them there). The
capture state holds one native dictionary; the run opens the Dictionaries
settings page, taps Dictionaries, Default, then the dictionary.
"""
import sim


def main():
    out = sim.out_dir('dictionary-delete', clean=True)
    data = sim.state(out / 'state', {'orientation': 'portrait', 'developer': True})
    sim.dictionary(data, 'Test dictionary', [('hello', 'meaning')])
    w, h, dpi = sim.DEVICES['pw6']
    # The Dictionaries settings page's rows start under the top bar; the
    # management screen's first row sits below its toolbar buttons.
    def row_center(index, toolbar=False):
        y = sim.mm(13.0, dpi) + sim.mm(2.0, dpi) + index * sim.mm(15.0, dpi) + sim.mm(15.0, dpi) // 2
        if toolbar:
            y += sim.mm(10.0, dpi) + sim.mm(3.0, dpi)
        return (w // 2, y)

    steps = [
        *sim.tap(row_center(0)),                  # Dictionaries
        *sim.tap(row_center(0, toolbar=True)),    # Default set
        *sim.tap(row_center(0, toolbar=True)),    # the dictionary (below Rename)
    ]
    sim.run(out / 'dictionary-delete.png', steps, data, device='pw6', screen='settings/dictionaries', quiet=False)
    print('captured', out / 'dictionary-delete.png')


if __name__ == '__main__':
    main()
