FROM python:3.13-slim
RUN pip install --no-cache-dir gunicorn==27.0.1 && useradd --uid 10001 --create-home syncuser && install -d -o syncuser -g syncuser /data
WORKDIR /app
COPY sync.py LICENSE ./
USER syncuser
CMD ["gunicorn", "--bind=0.0.0.0:8080", "--workers=2", "--timeout=60", "sync:app"]
