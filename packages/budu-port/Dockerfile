FROM node:22-alpine

WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --omit=dev

COPY server.mjs ./

ENV NODE_ENV=production \
    HOST=0.0.0.0 \
    PORT=4021

USER node
EXPOSE 4021

CMD ["node", "server.mjs"]
