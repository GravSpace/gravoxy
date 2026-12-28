# Shared server blocks included by both nginx-no-ka and nginx-ka.

server {
    listen 80 default_server reuseport;
    server_name bench.local;

    location / {
        proxy_pass http://backend;
        __PROXY_KA__
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }
}

server {
    listen 80;
    server_name bench-headers.local;
    server_tokens off;

    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header X-Bench-Proxy nginx-k6;
    add_header X-Bench-Policy "strict" always;
    add_header X-Bench-Env "bench" always;

    location /api {
        proxy_pass http://backend;
        __PROXY_KA__
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header X-Bench-Proxy nginx-k6;
        proxy_set_header X-Bench-Location api;
        add_header X-Bench-Policy "strict" always;
        add_header X-Bench-Env "bench" always;
        add_header X-Bench-Route api always;
    }

    location / {
        proxy_pass http://backend;
        __PROXY_KA__
    }
}

server {
    listen 443 ssl;
    server_name bench-tls.local nginx-noka-tls.local nginx-ka-tls.local;

    ssl_certificate     /etc/nginx/certs/bench.crt;
    ssl_certificate_key /etc/nginx/certs/bench.key;
    ssl_protocols       TLSv1.2 TLSv1.3;
    ssl_session_cache   shared:SSL:10m;
    ssl_session_timeout 10m;

    location / {
        proxy_pass http://backend;
        __PROXY_KA__
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto https;
    }
}
