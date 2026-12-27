#!/bin/sh
# As `claude setup-token`: shows its page, waits for the browser, prints the token. Nobody's account, and no network.
[ "$1" = setup-token ] || exit 2
printf 'Opening browser to sign in\r\n\033[2mhttps://claude.com/cai/oauth/authorize?code=true&client_id=fake\033[22m\r\n'
sleep 2
# In two parts, so that no scanner takes this file for a leak.
printf 'Your token:\r\n\033[33m%s%s\033[39m\r\nStore it securely.\r\n' 'sk-ant-' 'oat01-fake-fake-fake-fake-fake-fake'
