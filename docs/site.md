# Landing page handoff

Run `make site-preview` and open http://127.0.0.1:8174/. Restart after editing the files in site/. The page is static, uses the host root, and needs no Rust or Node build.

`make site-build` copies the homepage, standalone guides (/shortcuts/, /docs/, /get-started/ and /privacy/), CNAME, favicon, CSS and scripts into dist/site/. The Pages workflow publishes that directory on a push to main affecting the site or workflow, or on manual dispatch from main. Check the published domain, theme switch, replay, download and privacy links after deployment. No DNS or release changes are required.

## Browser tests

With Python 3.11+ and a virtual environment, run

    python3 -m pip install Pillow playwright
    python3 -m playwright install chromium firefox
    make site-test

The test opens a loopback server on a free port and writes screenshots into target/site-proofs/. Set CHROME or FIREFOX to an alternate compatible executable. To compare with the supplied design set REFERENCE to the extracted Tributary directory containing reference/ and proofs/. Pixel differences are reported for review because font rendering varies. Desktop screenshots use 1280 × 960 CSS pixels at DPR 1. The 200% reflow test uses a 640 × 480 viewport at DPR 2.

## Approved design adjustments

* The setup paragraph links directly to signed releases and distinguishes building online from running offline. The source commands remain copyable.
* White bold 19px text on the Night button changed from 2.91:1 on #ff6722 to 3.02:1 on #ff6020. At 950px and below the smaller lettering uses #07182a on the original orange, improving Day from 3.38:1 to 5.30:1 and Night from 2.91:1 to 6.15:1.
* Day links and the theme control use #c93d00 on hover for 4.64:1 against the paper, up from 3.10:1. The terminal uses pale blue focus outlines on dark backgrounds. Playback preserves the height of wrapped text.
* The site contains a local fictional transcript. It makes no external requests on load. Only the theme choice is stored.
