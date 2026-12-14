#!/usr/bin/env python3
"""Collects raw pools for a Last Call hand bank; `last_call_bank` turns them into the bank.

Source: GeckoTerminal's public API, version 2 (https://api.geckoterminal.com/api/v2), network
`solana`. It reads four endpoints and needs no key:
  /networks/solana/new_pools              launches, polled every 40 s during the intake
  /networks/solana/pools/multi/<a,b,...>  one batched screen at about 7 minutes old
  /networks/solana/pools/<a>/trades       the latest trades, straight after the screen
  /networks/solana/pools/<a>/ohlcv/minute minute candles once the pool is 76 minutes old

Rate limit, as observed in December 2026: the documented free allowance is about 30 calls a
minute, but at one call every 4.2 s (about 14 a minute) the API still answered 429 roughly once
every minute or two, and at 2.6 s far more often. This script keeps one call per `--gap` seconds
(4.2 by default) and backs off 45 s on a 429; it never runs calls in parallel.

The API's terms of use are the organizer's to check before an event; nothing here grants rights
to the data. The raw files hold real addresses, names and wallets: keep them out of any
repository. The bank tool keeps none of that.

Why the timing: the bank cuts each hand at the minute of the screen, at most 12 minutes after
launch, and needs a full hour of candles after the cut, so candles are fetched at 76 minutes.
The screen (enough trades in the last five minutes, enough reserve) uses only what a player
would know at decision time, so it does not bias the bank toward good outcomes. An empty trade
list is retried once within two minutes.

Usage:
  python3 last_call_collect.py --out DIR [--intake 2100] [--total 7100]
Run it the day before the event; `--total` must exceed `--intake` by at least 80 minutes so the
last launches taken in get their candles. Restarting with the same `--out` resumes.
"""
import argparse
import calendar
import json
import os
import sys
import time
import urllib.error
import urllib.request

BASE = 'https://api.geckoterminal.com/api/v2/networks/solana'
USER_AGENT = 'last-call-collector/1.0'
POLL_EVERY = 40.0
SCREEN_AT = 7 * 60
CANDLES_AT = 76 * 60
KINDS = ('pumpswap', 'pump-fun')
BACKOFF_S = 45


def parse_args():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--out', required=True, help='directory for the raw pool files')
    ap.add_argument('--intake', type=float, default=2100, help='seconds to take in new launches')
    ap.add_argument('--total', type=float, default=7100, help='seconds to run in all')
    ap.add_argument('--gap', type=float, default=4.2, help='seconds between calls')
    ap.add_argument('--min-reserve', type=float, default=1000.0,
                    help='reserve in USD at the screen; the bank applies its own floor later')
    ap.add_argument('--min-tx-m5', type=int, default=15, help='trades in the 5 minutes before the screen')
    return ap.parse_args()


class Api:
    def __init__(self, gap):
        self.gap = gap
        self.last = 0.0

    def get(self, path):
        wait = self.gap - (time.time() - self.last)
        if wait > 0:
            time.sleep(wait)
        self.last = time.time()
        req = urllib.request.Request(BASE + path, headers={'accept': 'application/json', 'user-agent': USER_AGENT})
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                return json.load(r)
        except urllib.error.HTTPError as e:
            if e.code == 429:
                print('rate limited; backing off %d s' % BACKOFF_S, flush=True)
                time.sleep(BACKOFF_S)
            else:
                print('http', e.code, flush=True)
            return None
        except Exception as e:  # a dropped connection should not end a two-hour run
            print('error', type(e).__name__, flush=True)
            return None


def created_ts(iso):
    return calendar.timegm(time.strptime(iso, '%Y-%m-%dT%H:%M:%SZ'))


def reserve_of(attrs):
    try:
        return float(attrs.get('reserve_in_usd') or 0)
    except (TypeError, ValueError):
        return 0.0


def main():
    args = parse_args()
    if args.total < args.intake + CANDLES_AT:
        sys.exit('--total must be at least --intake + %d seconds' % CANDLES_AT)
    os.makedirs(args.out, exist_ok=True)
    api = Api(args.gap)

    def save(p):
        path = os.path.join(args.out, p['address'] + '.json')
        with open(path + '.tmp', 'w') as f:
            json.dump(p, f)
        os.replace(path + '.tmp', path)

    kept = {}
    for name in os.listdir(args.out):
        if name.endswith('.json'):
            with open(os.path.join(args.out, name)) as f:
                p = json.load(f)
            kept[p['address']] = p
    candidates = {}  # address -> (created_ts, dex)
    seen = set(kept)
    screened = 0
    start = time.time()
    next_poll = 0.0
    next_note = 0.0
    print('resuming with', len(kept), 'kept pools', flush=True)
    while time.time() - start < args.total:
        now = time.time()
        intake = now - start < args.intake
        if now >= next_note:
            next_note = now + 300
            done = sum(1 for p in kept.values() if p['candles'] is not None)
            print('t+%dm candidates %d screened %d kept %d with candles %d'
                  % ((now - start) / 60, len(candidates), screened, len(kept), done), flush=True)
        if intake and now >= next_poll:
            next_poll = now + POLL_EVERY
            d = api.get('/new_pools?page=1')
            for r in (d or {}).get('data', []):
                a = r['attributes']
                dex = r['relationships']['dex']['data']['id']
                if a['address'] not in seen and dex in KINDS:
                    seen.add(a['address'])
                    candidates[a['address']] = (created_ts(a['pool_created_at']), dex)
            continue
        now = time.time()
        due = [addr for addr, c in candidates.items() if now - c[0] >= SCREEN_AT]
        need_trades = [p for p in kept.values()
                       if p['trades'] is None
                       or (p['trades'] == [] and not p.get('trades_retried') and now - p['screen_at'] < 120)]
        need_candles = [p for p in kept.values() if p['candles'] is None and now - p['created_ts'] >= CANDLES_AT]
        if need_trades:
            # The trades must describe the same moment as the screen, so they come first.
            p = need_trades[0]
            d = api.get('/pools/%s/trades' % p['address'])
            if p['trades'] == []:
                p['trades_retried'] = True
            p['trades'] = [t['attributes'] for t in (d or {}).get('data', [])] if d is not None else []
            p['trades_at'] = time.time()
            save(p)
        elif due:
            batch = due[:30]
            d = api.get('/pools/multi/' + ','.join(batch))
            got = {r['attributes']['address']: r['attributes'] for r in (d or {}).get('data', [])}
            for addr in batch:
                created, dex = candidates.pop(addr)
                screened += 1
                a = got.get(addr)
                if not a:
                    continue
                m5 = (a.get('transactions') or {}).get('m5') or {}
                busy = (m5.get('buys') or 0) + (m5.get('sells') or 0) >= args.min_tx_m5
                if busy and reserve_of(a) >= args.min_reserve:
                    p = {'address': addr, 'created_ts': created, 'dex': dex, 'screen': a,
                         'screen_at': time.time(), 'trades': None, 'candles': None}
                    kept[addr] = p
                    save(p)
        elif need_candles:
            p = min(need_candles, key=lambda p: p['created_ts'])
            d = api.get('/pools/%s/ohlcv/minute?aggregate=1&limit=200&currency=usd' % p['address'])
            ohlcv = ((d or {}).get('data') or {}).get('attributes', {}).get('ohlcv_list', [])
            p['candles'] = ohlcv if d is not None else []
            p['candles_at'] = time.time()
            save(p)
        else:
            if not intake and not candidates and all(p['candles'] is not None for p in kept.values()):
                break
            time.sleep(2)
    print('finished: screened', screened, 'kept', len(kept),
          'with candles', sum(1 for p in kept.values() if p['candles']), flush=True)


if __name__ == '__main__':
    main()
