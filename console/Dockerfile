# Copyright 2026 Zyvor AI Labs · https://zyvor.dev
# SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0
# GuestKit console: build the SPA, then serve it over HTTPS with the same server the old UI used.
FROM node:22-alpine AS build
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run build

FROM python:3.12-alpine
RUN apk add --no-cache openssl
WORKDIR /ui
COPY --from=build /src/dist /ui
COPY serve-https.py /ui/serve-https.py
EXPOSE 8443
CMD ["python3","serve-https.py","--port","8443","--dir","/ui"]
