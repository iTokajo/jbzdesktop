# jbzd.com.pl API notes

How each screen of jbzdesktop maps onto https://jbzd.com.pl. Update this when an endpoint changes.

## Requests

Base URL, required headers (User-Agent, client version, Accept-Language), auth header or cookies.

## Screens

| Screen (Route) | Endpoint | Pagination | Fields used |
|---|---|---|---|
| Home (`Nav("home")`) | | | |
| Search (`Search(q)`) | | | |
| Item page (`Item(id)`) | | | |

## Auth

Flow, token lifetime, refresh, where it's stored (`Config.session`).

## Not native

Anything that can't be done without a browser, and why.
