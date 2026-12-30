"""Builds the academic documents into docs/:  python3 build.py
Needs Google Chrome for the figures."""
import os

import protocol
import spec

DOCS = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

protocol.build(os.path.join(DOCS, 'proximity-logger-protocol.docx'))
spec.build(os.path.join(DOCS, 'proximity-logger-specification.docx'))
